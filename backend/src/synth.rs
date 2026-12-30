use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};

/// RFC 3986 unreserved characters (A-Z, a-z, 0-9, '-', '_', '.', '~') stay unencoded.
const URI_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
use serde::Serialize;
use serde_yaml::{Mapping, Value};

use crate::store::{Inbound, ProtocolType, StoreData};

#[derive(Debug, Clone, Serialize)]
pub struct ClientExport {
    #[serde(rename = "inboundId")]
    pub inbound_id: String,
    pub name: String,
    pub protocol: String,
    pub username: String,
    pub uri: String,
    #[serde(rename = "clashYaml")]
    pub clash_yaml: String,
}

/// Synthesize a complete Concord server `config.yaml` from the current store state.
pub fn synthesize_server_config(
    data: &StoreData,
    core_addr: &str,
    internal_secret: &str,
) -> Result<String, String> {
    let mut root = Mapping::new();
    root.insert(y_str("mode"), y_str("rule"));
    root.insert(
        y_str("log-level"),
        y_str(if data.settings.log_level.is_empty() {
            "warning"
        } else {
            &data.settings.log_level
        }),
    );
    root.insert(y_str("ipv6"), Value::Bool(data.settings.ipv6));
    root.insert(y_str("external-controller"), y_str(core_addr));
    root.insert(y_str("secret"), y_str(internal_secret));

    // Disable local client ports on server mode to save sockets & RAM
    root.insert(y_str("allow-lan"), Value::Bool(false));

    // Listeners
    let mut listeners: Vec<Value> = Vec::new();
    for inbound in &data.inbounds {
        if !inbound.enabled {
            continue;
        }
        listeners.push(Value::Mapping(build_listener_map(inbound)?));
    }
    if !listeners.is_empty() {
        root.insert(y_str("listeners"), Value::Sequence(listeners));
    }

    // Optional upstream proxy (e.g. local Cloudflare WARP SOCKS5 for streaming/AI unlock)
    let up = &data.settings.routing.upstream_proxy;
    if up.enabled && !up.server.trim().is_empty() && up.port > 0 {
        let mut p = Mapping::new();
        let proxy_name = if up.name.trim().is_empty() {
            "WARP-OUT"
        } else {
            up.name.trim()
        };
        p.insert(y_str("name"), y_str(proxy_name));
        p.insert(
            y_str("type"),
            y_str(if up.proxy_type == "http" { "http" } else { "socks5" }),
        );
        p.insert(y_str("server"), y_str(up.server.trim()));
        p.insert(y_str("port"), Value::Number(up.port.into()));
        if !up.username.trim().is_empty() {
            p.insert(y_str("username"), y_str(up.username.trim()));
        }
        if !up.password.trim().is_empty() {
            p.insert(y_str("password"), y_str(up.password.trim()));
        }
        p.insert(y_str("udp"), Value::Bool(true));
        root.insert(y_str("proxies"), Value::Sequence(vec![Value::Mapping(p)]));
    }

    // Outbound security & routing rules
    let mut rules: Vec<Value> = Vec::new();
    if data.settings.routing.block_private_ips {
        for cidr in [
            "127.0.0.0/8",
            "10.0.0.0/8",
            "172.16.0.0/12",
            "192.168.0.0/16",
            "169.254.0.0/16",
            "100.64.0.0/10",
            "::1/128",
            "fc00::/7",
            "fe80::/10",
        ] {
            rules.push(y_str(&format!("IP-CIDR,{cidr},REJECT,no-resolve")));
        }
    }
    if data.settings.routing.block_smtp {
        for port in [25, 465, 587] {
            rules.push(y_str(&format!("DST-PORT,{port},REJECT")));
        }
    }
    if up.enabled && !up.server.trim().is_empty() && up.port > 0 {
        let proxy_name = if up.name.trim().is_empty() {
            "WARP-OUT"
        } else {
            up.name.trim()
        };
        for domain in &up.domains {
            let d = domain.trim();
            if !d.is_empty() {
                rules.push(y_str(&format!("DOMAIN-SUFFIX,{d},{proxy_name}")));
            }
        }
    }
    for custom in &data.settings.routing.custom_rules {
        let line = custom.trim();
        if !line.is_empty() && !line.starts_with('#') {
            rules.push(y_str(line));
        }
    }
    rules.push(y_str("MATCH,DIRECT"));
    root.insert(y_str("rules"), Value::Sequence(rules));

    serde_yaml::to_string(&Value::Mapping(root))
        .map_err(|e| format!("serialize concord server config: {e}"))
}

fn build_listener_map(inb: &Inbound) -> Result<Mapping, String> {
    let mut m = Mapping::new();
    m.insert(y_str("name"), y_str(&inb.name));
    m.insert(y_str("type"), y_str(inb.protocol.as_str()));

    let listen = if inb.listen.trim().is_empty() {
        "0.0.0.0"
    } else {
        inb.listen.trim()
    };
    m.insert(y_str("listen"), y_str(listen));

    if let Ok(port_num) = inb.port.trim().parse::<u16>() {
        m.insert(y_str("port"), Value::Number(port_num.into()));
    } else {
        m.insert(y_str("port"), y_str(inb.port.trim()));
    }

    match inb.protocol {
        ProtocolType::Vless => {
            let mut users = Vec::new();
            for u in &inb.users {
                let mut um = Mapping::new();
                um.insert(y_str("username"), y_str(&u.username));
                um.insert(y_str("uuid"), y_str(&u.uuid));
                if !u.flow.trim().is_empty() {
                    um.insert(y_str("flow"), y_str(u.flow.trim()));
                }
                users.push(Value::Mapping(um));
            }
            m.insert(y_str("users"), Value::Sequence(users));
            attach_tcp_security(&mut m, inb);
            attach_tcp_transport(&mut m, inb, true);
            if inb.allow_insecure {
                m.insert(y_str("allow-insecure"), Value::Bool(true));
            }
        }
        ProtocolType::Hysteria2 => {
            let mut users = Mapping::new();
            for u in &inb.users {
                users.insert(y_str(&u.username), y_str(&u.password));
            }
            m.insert(y_str("users"), Value::Mapping(users));
            attach_cert_paths(&mut m, &inb.tls_domain);
            if !inb.obfs.trim().is_empty() && inb.obfs != "none" {
                m.insert(y_str("obfs"), y_str(inb.obfs.trim()));
                if !inb.obfs_password.trim().is_empty() {
                    m.insert(y_str("obfs-password"), y_str(inb.obfs_password.trim()));
                }
            }
            if !inb.up_mbps.trim().is_empty() {
                m.insert(y_str("up"), y_str(inb.up_mbps.trim()));
            }
            if !inb.down_mbps.trim().is_empty() {
                m.insert(y_str("down"), y_str(inb.down_mbps.trim()));
            }
            if inb.ignore_client_bandwidth {
                m.insert(y_str("ignore-client-bandwidth"), Value::Bool(true));
            }
            if !inb.masquerade.trim().is_empty() {
                m.insert(y_str("masquerade"), y_str(inb.masquerade.trim()));
            }
            if !inb.bbr_profile.trim().is_empty() {
                m.insert(y_str("bbr-profile"), y_str(inb.bbr_profile.trim()));
            }
            if !inb.alpn.is_empty() {
                m.insert(
                    y_str("alpn"),
                    Value::Sequence(inb.alpn.iter().map(|s| y_str(s)).collect()),
                );
            }
        }
        ProtocolType::Tuic => {
            let mut users = Mapping::new();
            for u in &inb.users {
                users.insert(y_str(&u.uuid), y_str(&u.password));
            }
            m.insert(y_str("users"), Value::Mapping(users));
            attach_cert_paths(&mut m, &inb.tls_domain);
            if !inb.congestion_controller.trim().is_empty() {
                m.insert(
                    y_str("congestion-controller"),
                    y_str(inb.congestion_controller.trim()),
                );
            }
            if !inb.bbr_profile.trim().is_empty() {
                m.insert(y_str("bbr-profile"), y_str(inb.bbr_profile.trim()));
            }
            if !inb.alpn.is_empty() {
                m.insert(
                    y_str("alpn"),
                    Value::Sequence(inb.alpn.iter().map(|s| y_str(s)).collect()),
                );
            }
        }
        ProtocolType::Anytls => {
            let mut users = Mapping::new();
            for u in &inb.users {
                users.insert(y_str(&u.username), y_str(&u.password));
            }
            m.insert(y_str("users"), Value::Mapping(users));
            attach_cert_paths(&mut m, &inb.tls_domain);
            if !inb.padding_scheme.trim().is_empty() {
                m.insert(y_str("padding-scheme"), y_str(inb.padding_scheme.trim()));
            }
            if inb.allow_insecure {
                m.insert(y_str("allow-insecure"), Value::Bool(true));
            }
        }
        ProtocolType::Trojan => {
            let mut users = Vec::new();
            for u in &inb.users {
                let mut um = Mapping::new();
                um.insert(y_str("username"), y_str(&u.username));
                um.insert(y_str("password"), y_str(&u.password));
                users.push(Value::Mapping(um));
            }
            m.insert(y_str("users"), Value::Sequence(users));
            attach_tcp_security(&mut m, inb);
            attach_tcp_transport(&mut m, inb, false);
            if inb.allow_insecure {
                m.insert(y_str("allow-insecure"), Value::Bool(true));
            }
        }
        ProtocolType::Shadowsocks => {
            m.insert(
                y_str("cipher"),
                y_str(if inb.cipher.trim().is_empty() {
                    "2022-blake3-aes-128-gcm"
                } else {
                    inb.cipher.trim()
                }),
            );
            m.insert(y_str("password"), y_str(&inb.password));
            m.insert(y_str("udp"), Value::Bool(inb.udp));
            if let Some(st) = &inb.shadow_tls {
                if st.enabled && !st.password.trim().is_empty() {
                    let mut stm = Mapping::new();
                    stm.insert(y_str("version"), Value::Number((st.version.clamp(1, 3)).into()));
                    stm.insert(y_str("password"), y_str(st.password.trim()));
                    let mut hs = Mapping::new();
                    hs.insert(y_str("dest"), y_str(st.handshake_dest.trim()));
                    stm.insert(y_str("handshake"), Value::Mapping(hs));
                    stm.insert(y_str("strict-mode"), Value::Bool(st.strict_mode));
                    m.insert(y_str("shadow-tls"), Value::Mapping(stm));
                }
            }
        }
        ProtocolType::Vmess => {
            let mut users = Vec::new();
            for u in &inb.users {
                let mut um = Mapping::new();
                um.insert(y_str("username"), y_str(&u.username));
                um.insert(y_str("uuid"), y_str(&u.uuid));
                um.insert(y_str("alterId"), Value::Number(u.alter_id.into()));
                users.push(Value::Mapping(um));
            }
            m.insert(y_str("users"), Value::Sequence(users));
            if inb.tls_enabled {
                attach_cert_paths(&mut m, &inb.tls_domain);
            }
            attach_tcp_transport(&mut m, inb, false);
        }
        ProtocolType::Naive => {
            let mut users = Vec::new();
            for u in &inb.users {
                let mut um = Mapping::new();
                um.insert(y_str("username"), y_str(&u.username));
                um.insert(y_str("password"), y_str(&u.password));
                users.push(Value::Mapping(um));
            }
            m.insert(y_str("users"), Value::Sequence(users));
            attach_cert_paths(&mut m, &inb.tls_domain);
            let nets: Vec<Value> = if inb.networks.is_empty() {
                vec![y_str("tcp")]
            } else {
                inb.networks.iter().map(|n| y_str(n)).collect()
            };
            m.insert(y_str("network"), Value::Sequence(nets));
            if !inb.congestion_controller.trim().is_empty() {
                m.insert(
                    y_str("congestion-controller"),
                    y_str(inb.congestion_controller.trim()),
                );
            }
            if !inb.bbr_profile.trim().is_empty() {
                m.insert(y_str("bbr-profile"), y_str(inb.bbr_profile.trim()));
            }
        }
    }

    Ok(m)
}

fn attach_cert_paths(m: &mut Mapping, domain: &str) {
    let d = domain.trim();
    if d.is_empty() {
        return;
    }
    m.insert(y_str("certificate"), y_str(&format!("certs/{d}/fullchain.pem")));
    m.insert(y_str("private-key"), y_str(&format!("certs/{d}/privkey.pem")));
}

fn attach_tcp_security(m: &mut Mapping, inb: &Inbound) {
    if let Some(r) = &inb.reality {
        if r.enabled && !r.private_key.trim().is_empty() {
            let mut rm = Mapping::new();
            rm.insert(y_str("dest"), y_str(r.dest.trim()));
            rm.insert(y_str("private-key"), y_str(r.private_key.trim()));
            rm.insert(
                y_str("short-id"),
                Value::Sequence(r.short_ids.iter().map(|s| y_str(s.trim())).collect()),
            );
            rm.insert(
                y_str("server-names"),
                Value::Sequence(r.server_names.iter().map(|s| y_str(s.trim())).collect()),
            );
            if r.max_time_difference > 0 {
                // Concord parses `max-time-difference` in microseconds (`Duration::from_micros`).
                // Concord Server stores/configures it in milliseconds (default 60_000 ms = 60s),
                // so convert sub-second values (< 1_000_000) to microseconds while preserving any
                // value already specified in microseconds.
                let max_time_diff_us = if r.max_time_difference < 1_000_000 {
                    r.max_time_difference.saturating_mul(1000)
                } else {
                    r.max_time_difference
                };
                rm.insert(
                    y_str("max-time-difference"),
                    Value::Number(max_time_diff_us.into()),
                );
            }
            m.insert(y_str("reality-config"), Value::Mapping(rm));
            return;
        }
    }
    if inb.tls_enabled {
        attach_cert_paths(m, &inb.tls_domain);
    }
}

fn attach_tcp_transport(m: &mut Mapping, inb: &Inbound, allow_xhttp: bool) {
    match inb.transport.trim() {
        "ws" => {
            let path = if inb.ws_path.trim().is_empty() {
                "/"
            } else {
                inb.ws_path.trim()
            };
            m.insert(y_str("ws-path"), y_str(path));
        }
        "grpc" => {
            if !inb.grpc_service_name.trim().is_empty() {
                m.insert(y_str("grpc-service-name"), y_str(inb.grpc_service_name.trim()));
            }
        }
        "xhttp" if allow_xhttp => {
            let mut xm = Mapping::new();
            let path = if inb.xhttp_path.trim().is_empty() {
                "/"
            } else {
                inb.xhttp_path.trim()
            };
            xm.insert(y_str("path"), y_str(path));
            if !inb.xhttp_host.trim().is_empty() {
                xm.insert(y_str("host"), y_str(inb.xhttp_host.trim()));
            }
            let mode = if inb.xhttp_mode.trim().is_empty() {
                "auto"
            } else {
                inb.xhttp_mode.trim()
            };
            xm.insert(y_str("mode"), y_str(mode));
            m.insert(y_str("xhttp-config"), Value::Mapping(xm));
        }
        _ => {}
    }
}

fn effective_tls_sni(inb: &Inbound) -> &str {
    if !inb.tls_sni.trim().is_empty() {
        inb.tls_sni.trim()
    } else {
        inb.tls_domain.trim()
    }
}

fn effective_client_host<'a>(inb: &'a Inbound, default_host: &'a str) -> &'a str {
    if !inb.public_host.trim().is_empty() {
        inb.public_host.trim()
    } else if !inb.tls_sni.trim().is_empty() {
        inb.tls_sni.trim()
    } else if !inb.tls_domain.trim().is_empty() && !inb.tls_domain.starts_with("self-") {
        inb.tls_domain.trim()
    } else if !default_host.trim().is_empty() {
        default_host.trim()
    } else {
        "YOUR_SERVER_IP"
    }
}

/// Prepend a server hostname prefix to a node label without duplicating it.
pub fn prefix_node_label(prefix: &str, base: &str) -> String {
    let p = prefix.trim();
    let b = base.trim();
    if p.is_empty() {
        return b.to_string();
    }
    if b.is_empty() {
        return p.to_string();
    }
    if b == p
        || b.starts_with(&format!("{p}-"))
        || b.starts_with(&format!("{p}_"))
        || b.starts_with(&format!("{p} "))
        || b.starts_with(&format!("{p}·"))
    {
        return b.to_string();
    }
    format!("{p}-{b}")
}

/// Export share URI + Clash/Concord proxy YAML entries for an inbound.
pub fn export_inbound_clients(
    inb: &Inbound,
    default_host: &str,
    node_prefix: &str,
) -> Vec<ClientExport> {
    let host = effective_client_host(inb, default_host);

    let primary_port = first_port(&inb.port);
    let raw_label = if inb.remark.trim().is_empty() {
        inb.name.trim()
    } else {
        inb.remark.trim()
    };
    let label_base = prefix_node_label(node_prefix, raw_label);

    if inb.protocol == ProtocolType::Shadowsocks {
        let uri = build_ss_uri(inb, host, primary_port, &label_base);
        let clash = build_clash_proxy_entry(inb, None, host, primary_port, &label_base);
        return vec![ClientExport {
            inbound_id: inb.id.clone(),
            name: label_base,
            protocol: inb.protocol.as_str().to_string(),
            username: "default".to_string(),
            uri,
            clash_yaml: serde_yaml::to_string(&clash).unwrap_or_default(),
        }];
    }

    let mut out = Vec::new();
    for (idx, u) in inb.users.iter().enumerate() {
        let node_name = if inb.users.len() > 1 && !u.username.trim().is_empty() {
            format!("{label_base}-{}", u.username.trim())
        } else if idx > 0 {
            format!("{label_base}-{}", idx + 1)
        } else {
            label_base.clone()
        };
        let uri = build_user_uri(inb, u, host, primary_port, &node_name);
        let clash = build_clash_proxy_entry(inb, Some(u), host, primary_port, &node_name);
        out.push(ClientExport {
            inbound_id: inb.id.clone(),
            name: node_name,
            protocol: inb.protocol.as_str().to_string(),
            username: if u.username.is_empty() {
                "default".to_string()
            } else {
                u.username.clone()
            },
            uri,
            clash_yaml: serde_yaml::to_string(&clash).unwrap_or_default(),
        });
    }
    out
}

/// Generate a complete, ready-to-import Concord / FlClash / Mihomo YAML subscription.
pub fn build_clash_subscription(
    data: &StoreData,
    fallback_host: &str,
    node_prefix: &str,
) -> String {
    let default_host = if data.settings.public_host.trim().is_empty() {
        fallback_host
    } else {
        data.settings.public_host.trim()
    };

    let mut proxies: Vec<Value> = Vec::new();
    let mut proxy_names: Vec<Value> = Vec::new();

    for inb in &data.inbounds {
        if !inb.enabled {
            continue;
        }
        let host = effective_client_host(inb, default_host);
        let port = first_port(&inb.port);
        let raw_label = if inb.remark.trim().is_empty() {
            inb.name.trim()
        } else {
            inb.remark.trim()
        };
        let label = prefix_node_label(node_prefix, raw_label);

        if inb.protocol == ProtocolType::Shadowsocks {
            let entry = build_clash_proxy_entry(inb, None, host, port, &label);
            proxy_names.push(y_str(&label));
            proxies.push(entry);
        } else if let Some(u) = inb.users.first() {
            let entry = build_clash_proxy_entry(inb, Some(u), host, port, &label);
            proxy_names.push(y_str(&label));
            proxies.push(entry);
        }
    }

    let mut root = Mapping::new();
    root.insert(y_str("mixed-port"), Value::Number(7890.into()));
    root.insert(y_str("allow-lan"), Value::Bool(false));
    root.insert(y_str("mode"), y_str("rule"));
    root.insert(y_str("log-level"), y_str("info"));
    root.insert(y_str("ipv6"), Value::Bool(data.settings.ipv6));
    root.insert(y_str("proxies"), Value::Sequence(proxies));

    let mut select_list = vec![y_str("Auto")];
    select_list.extend(proxy_names.iter().cloned());
    select_list.push(y_str("DIRECT"));

    let mut g_proxy = Mapping::new();
    g_proxy.insert(y_str("name"), y_str("Proxy"));
    g_proxy.insert(y_str("type"), y_str("select"));
    g_proxy.insert(y_str("proxies"), Value::Sequence(select_list));

    let mut g_auto = Mapping::new();
    g_auto.insert(y_str("name"), y_str("Auto"));
    g_auto.insert(y_str("type"), y_str("url-test"));
    g_auto.insert(
        y_str("proxies"),
        Value::Sequence(if proxy_names.is_empty() {
            vec![y_str("DIRECT")]
        } else {
            proxy_names
        }),
    );
    g_auto.insert(y_str("url"), y_str("https://www.gstatic.com/generate_204"));
    g_auto.insert(y_str("interval"), Value::Number(300.into()));

    root.insert(
        y_str("proxy-groups"),
        Value::Sequence(vec![Value::Mapping(g_proxy), Value::Mapping(g_auto)]),
    );
    root.insert(
        y_str("rules"),
        Value::Sequence(vec![
            y_str("IP-CIDR,127.0.0.0/8,DIRECT,no-resolve"),
            y_str("IP-CIDR,10.0.0.0/8,DIRECT,no-resolve"),
            y_str("IP-CIDR,172.16.0.0/12,DIRECT,no-resolve"),
            y_str("IP-CIDR,192.168.0.0/16,DIRECT,no-resolve"),
            y_str("GEOIP,CN,DIRECT,no-resolve"),
            y_str("MATCH,Proxy"),
        ]),
    );

    serde_yaml::to_string(&Value::Mapping(root)).unwrap_or_default()
}

pub fn build_base64_uri_subscription(
    data: &StoreData,
    fallback_host: &str,
    node_prefix: &str,
) -> String {
    let default_host = if data.settings.public_host.trim().is_empty() {
        fallback_host
    } else {
        data.settings.public_host.trim()
    };
    let mut lines = Vec::new();
    for inb in &data.inbounds {
        if !inb.enabled {
            continue;
        }
        if let Some(first) = export_inbound_clients(inb, default_host, node_prefix)
            .into_iter()
            .next()
        {
            if !first.uri.is_empty() {
                lines.push(first.uri);
            }
        }
    }
    STANDARD.encode(lines.join("\n"))
}

fn build_ss_uri(inb: &Inbound, host: &str, port: u16, label: &str) -> String {
    let userinfo = STANDARD.encode(format!("{}:{}", inb.cipher, inb.password));
    let h = format_host(host);
    format!("ss://{userinfo}@{h}:{port}#{}", enc(label))
}

fn build_user_uri(
    inb: &Inbound,
    u: &crate::store::InboundUser,
    host: &str,
    port: u16,
    label: &str,
) -> String {
    let h = format_host(host);
    match inb.protocol {
        ProtocolType::Vless => {
            let mut q = vec![("encryption", "none".to_string())];
            let net = match inb.transport.trim() {
                "ws" => "ws",
                "grpc" => "grpc",
                "xhttp" => "xhttp",
                _ => "tcp",
            };
            q.push(("type", net.to_string()));
            if net == "ws" && !inb.ws_path.is_empty() {
                q.push(("path", inb.ws_path.clone()));
            } else if net == "grpc" && !inb.grpc_service_name.is_empty() {
                q.push(("serviceName", inb.grpc_service_name.clone()));
            } else if net == "xhttp" {
                if !inb.xhttp_path.is_empty() {
                    q.push(("path", inb.xhttp_path.clone()));
                }
                if !inb.xhttp_host.is_empty() {
                    q.push(("host", inb.xhttp_host.clone()));
                }
                if !inb.xhttp_mode.is_empty() {
                    q.push(("mode", inb.xhttp_mode.clone()));
                }
            }
            if !u.flow.trim().is_empty() {
                q.push(("flow", u.flow.trim().to_string()));
            }
            if let Some(r) = &inb.reality {
                if r.enabled {
                    q.push(("security", "reality".to_string()));
                    q.push(("pbk", r.public_key.clone()));
                    if let Some(sni) = r.server_names.first() {
                        q.push(("sni", sni.clone()));
                    }
                    if let Some(sid) = r.short_ids.first() {
                        q.push(("sid", sid.clone()));
                    }
                    let fp = if r.fingerprint.trim().is_empty() {
                        "chrome"
                    } else {
                        r.fingerprint.trim()
                    };
                    q.push(("fp", fp.to_string()));
                }
            } else if inb.tls_enabled {
                q.push(("security", "tls".to_string()));
                let sni = effective_tls_sni(inb);
                if !sni.is_empty() {
                    q.push(("sni", sni.to_string()));
                }
            }
            format!("vless://{}@{h}:{port}?{}#{}", enc(&u.uuid), join_query(&q), enc(label))
        }
        ProtocolType::Hysteria2 => {
            let mut q = Vec::new();
            let sni = effective_tls_sni(inb);
            if !sni.is_empty() {
                q.push(("sni", sni.to_string()));
            }
            if inb.skip_cert_verify {
                q.push(("insecure", "1".to_string()));
            }
            if !inb.obfs.is_empty() && inb.obfs != "none" {
                q.push(("obfs", inb.obfs.clone()));
                q.push(("obfs-password", inb.obfs_password.clone()));
            }
            if !inb.port_hopping.trim().is_empty() {
                q.push(("mport", inb.port_hopping.trim().to_string()));
            }
            let qs = if q.is_empty() {
                String::new()
            } else {
                format!("?{}", join_query(&q))
            };
            format!("hysteria2://{}@{h}:{port}{qs}#{}", enc(&u.password), enc(label))
        }
        ProtocolType::Tuic => {
            let mut q = vec![
                (
                    "congestion_control",
                    if inb.congestion_controller.is_empty() {
                        "bbr".to_string()
                    } else {
                        inb.congestion_controller.clone()
                    },
                ),
                (
                    "alpn",
                    if inb.alpn.is_empty() {
                        "h3".to_string()
                    } else {
                        inb.alpn.join(",")
                    },
                ),
            ];
            let sni = effective_tls_sni(inb);
            if !sni.is_empty() {
                q.push(("sni", sni.to_string()));
            }
            if inb.skip_cert_verify {
                q.push(("allow_insecure", "1".to_string()));
            }
            format!(
                "tuic://{}:{}@{h}:{port}?{}#{}",
                enc(&u.uuid),
                enc(&u.password),
                join_query(&q),
                enc(label)
            )
        }
        ProtocolType::Anytls => {
            let mut q = Vec::new();
            let sni = effective_tls_sni(inb);
            if !sni.is_empty() {
                q.push(("sni", sni.to_string()));
            }
            if inb.skip_cert_verify {
                q.push(("insecure", "1".to_string()));
            }
            let qs = if q.is_empty() {
                String::new()
            } else {
                format!("?{}", join_query(&q))
            };
            format!("anytls://{}@{h}:{port}{qs}#{}", enc(&u.password), enc(label))
        }
        ProtocolType::Trojan => {
            let mut q = Vec::new();
            if let Some(r) = &inb.reality {
                if r.enabled {
                    q.push(("security", "reality".to_string()));
                    q.push(("pbk", r.public_key.clone()));
                    if let Some(sni) = r.server_names.first() {
                        q.push(("sni", sni.clone()));
                    }
                    if let Some(sid) = r.short_ids.first() {
                        q.push(("sid", sid.clone()));
                    }
                }
            } else {
                let sni = effective_tls_sni(inb);
                if !sni.is_empty() {
                    q.push(("sni", sni.to_string()));
                }
            }
            if inb.transport == "ws" {
                q.push(("type", "ws".to_string()));
                q.push(("path", inb.ws_path.clone()));
            } else if inb.transport == "grpc" {
                q.push(("type", "grpc".to_string()));
                q.push(("serviceName", inb.grpc_service_name.clone()));
            }
            let qs = if q.is_empty() {
                String::new()
            } else {
                format!("?{}", join_query(&q))
            };
            format!("trojan://{}@{h}:{port}{qs}#{}", enc(&u.password), enc(label))
        }
        ProtocolType::Vmess => {
            let net = match inb.transport.trim() {
                "ws" => "ws",
                "grpc" => "grpc",
                _ => "tcp",
            };
            let sni = effective_tls_sni(inb);
            let payload = serde_json::json!({
                "v": "2",
                "ps": label,
                "add": host,
                "port": port.to_string(),
                "id": u.uuid,
                "aid": u.alter_id.to_string(),
                "net": net,
                "type": "none",
                "host": sni,
                "path": if net == "ws" { &inb.ws_path } else if net == "grpc" { &inb.grpc_service_name } else { "" },
                "tls": if inb.tls_enabled { "tls" } else { "" },
                "sni": sni,
            });
            format!("vmess://{}", STANDARD.encode(payload.to_string()))
        }
        ProtocolType::Naive => {
            let scheme = if inb.networks.iter().any(|n| n == "udp") {
                "naive+quic"
            } else {
                "naive+https"
            };
            format!(
                "{scheme}://{}:{}@{h}:{port}#{}",
                enc(&u.username),
                enc(&u.password),
                enc(label)
            )
        }
        ProtocolType::Shadowsocks => build_ss_uri(inb, host, port, label),
    }
}

fn build_clash_proxy_entry(
    inb: &Inbound,
    user: Option<&crate::store::InboundUser>,
    host: &str,
    port: u16,
    name: &str,
) -> Value {
    let mut m = Mapping::new();
    m.insert(y_str("name"), y_str(name));
    m.insert(
        y_str("type"),
        y_str(match inb.protocol {
            ProtocolType::Shadowsocks => "ss",
            _ => inb.protocol.as_str(),
        }),
    );
    m.insert(y_str("server"), y_str(host));
    m.insert(y_str("port"), Value::Number(port.into()));

    match inb.protocol {
        ProtocolType::Vless => {
            if let Some(u) = user {
                m.insert(y_str("uuid"), y_str(&u.uuid));
                if !u.flow.trim().is_empty() {
                    m.insert(y_str("flow"), y_str(u.flow.trim()));
                }
            }
            m.insert(y_str("udp"), Value::Bool(true));
            if let Some(r) = &inb.reality {
                if r.enabled {
                    m.insert(y_str("tls"), Value::Bool(true));
                    if let Some(sni) = r.server_names.first() {
                        m.insert(y_str("servername"), y_str(sni));
                    }
                    let fp = if r.fingerprint.trim().is_empty() {
                        "chrome"
                    } else {
                        r.fingerprint.trim()
                    };
                    m.insert(y_str("client-fingerprint"), y_str(fp));
                    let mut ro = Mapping::new();
                    ro.insert(y_str("public-key"), y_str(&r.public_key));
                    if let Some(sid) = r.short_ids.first() {
                        ro.insert(y_str("short-id"), y_str(sid));
                    }
                    m.insert(y_str("reality-opts"), Value::Mapping(ro));
                }
            } else if inb.tls_enabled {
                m.insert(y_str("tls"), Value::Bool(true));
                let sni = effective_tls_sni(inb);
                if !sni.is_empty() {
                    m.insert(y_str("servername"), y_str(sni));
                }
                if inb.skip_cert_verify {
                    m.insert(y_str("skip-cert-verify"), Value::Bool(true));
                }
            }
            attach_clash_transport(&mut m, inb);
        }
        ProtocolType::Hysteria2 => {
            if let Some(u) = user {
                m.insert(y_str("password"), y_str(&u.password));
            }
            if !inb.port_hopping.trim().is_empty() {
                m.insert(y_str("ports"), y_str(inb.port_hopping.trim()));
            }
            let sni = effective_tls_sni(inb);
            if !sni.is_empty() {
                m.insert(y_str("sni"), y_str(sni));
            }
            if inb.skip_cert_verify {
                m.insert(y_str("skip-cert-verify"), Value::Bool(true));
            }
            if !inb.obfs.is_empty() && inb.obfs != "none" {
                m.insert(y_str("obfs"), y_str(&inb.obfs));
                m.insert(y_str("obfs-password"), y_str(&inb.obfs_password));
            }
            if !inb.up_mbps.is_empty() {
                m.insert(y_str("up"), y_str(&inb.up_mbps));
            }
            if !inb.down_mbps.is_empty() {
                m.insert(y_str("down"), y_str(&inb.down_mbps));
            }
        }
        ProtocolType::Tuic => {
            if let Some(u) = user {
                m.insert(y_str("uuid"), y_str(&u.uuid));
                m.insert(y_str("password"), y_str(&u.password));
            }
            let sni = effective_tls_sni(inb);
            if !sni.is_empty() {
                m.insert(y_str("sni"), y_str(sni));
            }
            if inb.skip_cert_verify {
                m.insert(y_str("skip-cert-verify"), Value::Bool(true));
            }
            m.insert(
                y_str("congestion-controller"),
                y_str(if inb.congestion_controller.is_empty() {
                    "bbr"
                } else {
                    &inb.congestion_controller
                }),
            );
            m.insert(y_str("udp-relay-mode"), y_str("native"));
            m.insert(
                y_str("alpn"),
                Value::Sequence(if inb.alpn.is_empty() {
                    vec![y_str("h3")]
                } else {
                    inb.alpn.iter().map(|a| y_str(a)).collect()
                }),
            );
        }
        ProtocolType::Anytls => {
            if let Some(u) = user {
                m.insert(y_str("password"), y_str(&u.password));
            }
            m.insert(y_str("udp"), Value::Bool(true));
            let sni = effective_tls_sni(inb);
            if !sni.is_empty() {
                m.insert(y_str("sni"), y_str(sni));
            }
            if inb.skip_cert_verify {
                m.insert(y_str("skip-cert-verify"), Value::Bool(true));
            }
            m.insert(y_str("client-fingerprint"), y_str("chrome"));
        }
        ProtocolType::Trojan => {
            if let Some(u) = user {
                m.insert(y_str("password"), y_str(&u.password));
            }
            m.insert(y_str("udp"), Value::Bool(true));
            let sni = effective_tls_sni(inb);
            if !sni.is_empty() {
                m.insert(y_str("sni"), y_str(sni));
            }
            if inb.skip_cert_verify {
                m.insert(y_str("skip-cert-verify"), Value::Bool(true));
            }
            attach_clash_transport(&mut m, inb);
        }
        ProtocolType::Shadowsocks => {
            m.insert(y_str("cipher"), y_str(&inb.cipher));
            m.insert(y_str("password"), y_str(&inb.password));
            m.insert(y_str("udp"), Value::Bool(inb.udp));
            if let Some(st) = &inb.shadow_tls {
                if st.enabled {
                    m.insert(y_str("plugin"), y_str("shadow-tls"));
                    let mut po = Mapping::new();
                    po.insert(
                        y_str("host"),
                        y_str(st.handshake_dest.split(':').next().unwrap_or(&st.handshake_dest)),
                    );
                    po.insert(y_str("password"), y_str(&st.password));
                    po.insert(y_str("version"), Value::Number(st.version.into()));
                    m.insert(y_str("plugin-opts"), Value::Mapping(po));
                }
            }
        }
        ProtocolType::Vmess => {
            if let Some(u) = user {
                m.insert(y_str("uuid"), y_str(&u.uuid));
                m.insert(y_str("alterId"), Value::Number(u.alter_id.into()));
            }
            m.insert(y_str("cipher"), y_str("auto"));
            m.insert(y_str("udp"), Value::Bool(true));
            m.insert(y_str("tls"), Value::Bool(inb.tls_enabled));
            let sni = effective_tls_sni(inb);
            if !sni.is_empty() {
                m.insert(y_str("servername"), y_str(sni));
            }
            attach_clash_transport(&mut m, inb);
        }
        ProtocolType::Naive => {
            if let Some(u) = user {
                m.insert(y_str("username"), y_str(&u.username));
                m.insert(y_str("password"), y_str(&u.password));
            }
            let sni = effective_tls_sni(inb);
            if !sni.is_empty() {
                m.insert(y_str("sni"), y_str(sni));
            }
            if inb.networks.iter().any(|n| n == "udp") {
                m.insert(y_str("quic"), Value::Bool(true));
            }
            if inb.skip_cert_verify {
                m.insert(y_str("skip-cert-verify"), Value::Bool(true));
            }
        }
    }

    Value::Mapping(m)
}

fn attach_clash_transport(m: &mut Mapping, inb: &Inbound) {
    match inb.transport.trim() {
        "ws" => {
            m.insert(y_str("network"), y_str("ws"));
            let mut opts = Mapping::new();
            opts.insert(
                y_str("path"),
                y_str(if inb.ws_path.is_empty() { "/" } else { &inb.ws_path }),
            );
            m.insert(y_str("ws-opts"), Value::Mapping(opts));
        }
        "grpc" => {
            m.insert(y_str("network"), y_str("grpc"));
            let mut opts = Mapping::new();
            opts.insert(y_str("grpc-service-name"), y_str(&inb.grpc_service_name));
            m.insert(y_str("grpc-opts"), Value::Mapping(opts));
        }
        "xhttp" => {
            m.insert(y_str("network"), y_str("xhttp"));
            let mut opts = Mapping::new();
            opts.insert(
                y_str("path"),
                y_str(if inb.xhttp_path.is_empty() {
                    "/"
                } else {
                    &inb.xhttp_path
                }),
            );
            if !inb.xhttp_host.is_empty() {
                opts.insert(y_str("host"), y_str(&inb.xhttp_host));
            }
            if !inb.xhttp_mode.is_empty() {
                opts.insert(y_str("mode"), y_str(&inb.xhttp_mode));
            }
            m.insert(y_str("xhttp-opts"), Value::Mapping(opts));
        }
        _ => {}
    }
}

fn first_port(raw: &str) -> u16 {
    let first = raw.split([',', '-', '/']).next().unwrap_or("443").trim();
    first.parse::<u16>().unwrap_or(443)
}

fn format_host(host: &str) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    }
}

fn enc(s: &str) -> String {
    utf8_percent_encode(s, URI_ENCODE_SET).to_string()
}

fn join_query(pairs: &[(&str, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{k}={}", enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn y_str(s: &str) -> Value {
    Value::String(s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{generate_reality_keypair, generate_uuid};
    use crate::store::{InboundUser, RealityConfig};
    use chrono::Utc;

    #[test]
    fn test_synthesize_vless_reality_and_export() {
        let kp = generate_reality_keypair();
        let uid = generate_uuid();
        let now = Utc::now();
        let inb = Inbound {
            id: "inb1".into(),
            name: "vless-reality".into(),
            remark: "US-GIA-Reality".into(),
            protocol: ProtocolType::Vless,
            enabled: true,
            ip_family: "ipv4".into(),
            listen: "0.0.0.0".into(),
            port: "443".into(),
            port_hopping: String::new(),
            public_host: String::new(),
            tls_domain: String::new(),
            tls_sni: String::new(),
            tls_enabled: false,
            skip_cert_verify: false,
            alpn: vec![],
            transport: "tcp".into(),
            ws_path: String::new(),
            grpc_service_name: String::new(),
            xhttp_path: String::new(),
            xhttp_host: String::new(),
            xhttp_mode: String::new(),
            reality: Some(RealityConfig {
                enabled: true,
                dest: "www.apple.com:443".into(),
                server_names: vec!["www.apple.com".into()],
                private_key: kp.private_key.clone(),
                public_key: kp.public_key.clone(),
                short_ids: vec![kp.short_id.clone()],
                max_time_difference: 60000,
                fingerprint: "chrome".into(),
            }),
            cipher: String::new(),
            password: String::new(),
            udp: true,
            shadow_tls: None,
            obfs: String::new(),
            obfs_password: String::new(),
            up_mbps: String::new(),
            down_mbps: String::new(),
            ignore_client_bandwidth: false,
            masquerade: String::new(),
            congestion_controller: String::new(),
            bbr_profile: String::new(),
            padding_scheme: String::new(),
            networks: vec![],
            allow_insecure: false,
            users: vec![InboundUser {
                username: "owner".into(),
                uuid: uid.clone(),
                password: String::new(),
                flow: "xtls-rprx-vision".into(),
                alter_id: 0,
            }],
            created_at: now,
            updated_at: now,
        };

        let mut data = StoreData::default();
        data.settings.public_host = "node.example.com".into();
        data.inbounds.push(inb.clone());

        let yaml = synthesize_server_config(&data, "127.0.0.1:19099", "sec").unwrap();
        assert!(yaml.contains("type: vless"));
        assert!(yaml.contains("reality-config:"));
        assert!(yaml.contains("dest: www.apple.com:443"));
        assert!(yaml.contains("max-time-difference: 60000000"));
        assert!(yaml.contains("xtls-rprx-vision"));
        assert!(yaml.contains("IP-CIDR,127.0.0.0/8,REJECT,no-resolve"));
        assert!(yaml.contains("MATCH,DIRECT"));

        let exports = export_inbound_clients(&inb, "node.example.com", "");
        assert_eq!(exports.len(), 1);
        assert!(exports[0].uri.starts_with(&format!("vless://{uid}@node.example.com:443?")));
        assert!(exports[0].uri.contains("security=reality"));
        assert!(exports[0].clash_yaml.contains("reality-opts:"));

        // Hostname prefix applied consistently to single export, Clash YAML, and URI subscription
        let prefixed = export_inbound_clients(&inb, "node.example.com", "oracle-osaka");
        assert_eq!(prefixed[0].name, "oracle-osaka-US-GIA-Reality");
        assert!(prefixed[0].uri.ends_with("#oracle-osaka-US-GIA-Reality"));
        assert!(prefixed[0].clash_yaml.contains("name: oracle-osaka-US-GIA-Reality"));

        let clash_sub = build_clash_subscription(&data, "node.example.com", "oracle-osaka");
        assert!(clash_sub.contains("name: oracle-osaka-US-GIA-Reality"));
        assert!(clash_sub.contains("- oracle-osaka-US-GIA-Reality"));

        let uri_sub = build_base64_uri_subscription(&data, "node.example.com", "oracle-osaka");
        let decoded = String::from_utf8(STANDARD.decode(uri_sub).unwrap()).unwrap();
        assert!(decoded.ends_with("#oracle-osaka-US-GIA-Reality"));

        // Avoid duplicate prefixing when label already begins with hostname
        assert_eq!(
            prefix_node_label("oracle-osaka", "oracle-osaka-US-GIA-Reality"),
            "oracle-osaka-US-GIA-Reality"
        );
        assert_eq!(prefix_node_label("", "US-GIA-Reality"), "US-GIA-Reality");
    }
}
