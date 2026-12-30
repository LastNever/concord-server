use std::fs;
use std::process::Command;

use serde::Serialize;

use crate::store::{Inbound, ProtocolType};

#[derive(Debug, Clone, Serialize)]
pub struct SystemMetrics {
    pub os: String,
    pub arch: String,
    pub kernel: String,
    pub hostname: String,
    #[serde(rename = "uptimeSeconds")]
    pub uptime_seconds: u64,
    #[serde(rename = "cpuCores")]
    pub cpu_cores: usize,
    #[serde(rename = "loadAvg")]
    pub load_avg: [f64; 3],
    #[serde(rename = "memTotalBytes")]
    pub mem_total_bytes: u64,
    #[serde(rename = "memAvailableBytes")]
    pub mem_available_bytes: u64,
    #[serde(rename = "memUsedBytes")]
    pub mem_used_bytes: u64,
    #[serde(rename = "swapTotalBytes")]
    pub swap_total_bytes: u64,
    #[serde(rename = "swapUsedBytes")]
    pub swap_used_bytes: u64,
    #[serde(rename = "netRxBytes")]
    pub net_rx_bytes: u64,
    #[serde(rename = "netTxBytes")]
    pub net_tx_bytes: u64,
    #[serde(rename = "ipv6Addresses")]
    pub ipv6_addresses: Vec<String>,
    #[serde(rename = "isRoot")]
    pub is_root: bool,
    pub tuning: KernelTuningStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct KernelTuningStatus {
    #[serde(rename = "congestionControl")]
    pub congestion_control: String,
    #[serde(rename = "availableCongestion")]
    pub available_congestion: Vec<String>,
    #[serde(rename = "bbrEnabled")]
    pub bbr_enabled: bool,
    #[serde(rename = "defaultQdisc")]
    pub default_qdisc: String,
    #[serde(rename = "rmemMax")]
    pub rmem_max: u64,
    #[serde(rename = "wmemMax")]
    pub wmem_max: u64,
    #[serde(rename = "tcpFastopen")]
    pub tcp_fastopen: u32,
    #[serde(rename = "ipForward")]
    pub ip_forward: bool,
    #[serde(rename = "quicBuffersOptimal")]
    pub quic_buffers_optimal: bool,
    #[serde(rename = "canModifySysctl")]
    pub can_modify_sysctl: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortAuditEntry {
    pub name: String,
    pub protocol: String,
    pub listen: String,
    pub port: String,
    #[serde(rename = "l4Proto")]
    pub l4_proto: String,
    #[serde(rename = "portHopping")]
    pub port_hopping: String,
    pub exposed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FirewallGuide {
    pub ports: Vec<PortAuditEntry>,
    #[serde(rename = "ufwCommands")]
    pub ufw_commands: Vec<String>,
    #[serde(rename = "nftCommands")]
    pub nft_commands: Vec<String>,
    #[serde(rename = "iptablesCommands")]
    pub iptables_commands: Vec<String>,
    #[serde(rename = "portHoppingCommands")]
    pub port_hopping_commands: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FirewallActionResult {
    pub managed: bool,
    pub backend: String,
    pub opened: Vec<String>,
    pub closed: Vec<String>,
    pub warnings: Vec<String>,
    #[serde(rename = "cloudHint")]
    pub cloud_hint: bool,
}

pub fn detect_hostname() -> String {
    read_trimmed("/proc/sys/kernel/hostname")
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "concord-vps".into())
}

pub fn collect_metrics() -> SystemMetrics {
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    let (mem_total, mem_avail, swap_total, swap_free) = read_meminfo();
    let mem_used = mem_total.saturating_sub(mem_avail);
    let swap_used = swap_total.saturating_sub(swap_free);
    let (net_rx, net_tx) = read_net_dev();

    SystemMetrics {
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        kernel: read_trimmed("/proc/sys/kernel/osrelease").unwrap_or_else(|| "unknown".into()),
        hostname: detect_hostname(),
        uptime_seconds: read_uptime(),
        cpu_cores,
        load_avg: read_loadavg(),
        mem_total_bytes: mem_total,
        mem_available_bytes: mem_avail,
        mem_used_bytes: mem_used,
        swap_total_bytes: swap_total,
        swap_used_bytes: swap_used,
        net_rx_bytes: net_rx,
        net_tx_bytes: net_tx,
        ipv6_addresses: detect_global_ipv6_addresses(),
        is_root: is_root_user(),
        tuning: read_kernel_tuning(),
    }
}

/// Detect global unicast IPv6 addresses directly from Linux `/proc/net/if_inet6`
/// (zero external requests, skips loopback, link-local, ULA, and container bridge interfaces).
pub fn detect_global_ipv6_addresses() -> Vec<String> {
    let Ok(content) = fs::read_to_string("/proc/net/if_inet6") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in content.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 6 {
            continue;
        }
        let hex_ip = cols[0];
        let scope = cols[3];
        let iface = cols[5];
        // 00 == global scope
        if scope != "00" || hex_ip.len() != 32 {
            continue;
        }
        if iface == "lo"
            || iface.starts_with("docker")
            || iface.starts_with("br-")
            || iface.starts_with("veth")
            || iface.starts_with("virbr")
        {
            continue;
        }
        let mut bytes = [0u8; 16];
        let mut ok = true;
        for i in 0..16 {
            if let Ok(b) = u8::from_str_radix(&hex_ip[i * 2..i * 2 + 2], 16) {
                bytes[i] = b;
            } else {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        let addr = std::net::Ipv6Addr::from(bytes);
        let seg0 = addr.segments()[0];
        // Exclude loopback, link-local (fe80::/10), ULA (fc00::/7), multicast (ff00::/8)
        if addr.is_loopback()
            || addr.is_unspecified()
            || addr.is_multicast()
            || (seg0 & 0xffc0) == 0xfe80
            || (seg0 & 0xfe00) == 0xfc00
        {
            continue;
        }
        let s = addr.to_string();
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

pub fn read_kernel_tuning() -> KernelTuningStatus {
    let cc = read_trimmed("/proc/sys/net/ipv4/tcp_congestion_control")
        .unwrap_or_else(|| "unknown".into());
    let avail = read_trimmed("/proc/sys/net/ipv4/tcp_available_congestion_control")
        .map(|s| s.split_whitespace().map(String::from).collect())
        .unwrap_or_default();
    let qdisc =
        read_trimmed("/proc/sys/net/core/default_qdisc").unwrap_or_else(|| "unknown".into());
    let rmem_max = read_trimmed("/proc/sys/net/core/rmem_max")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let wmem_max = read_trimmed("/proc/sys/net/core/wmem_max")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let tcp_fastopen = read_trimmed("/proc/sys/net/ipv4/tcp_fastopen")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let ip_forward = read_trimmed("/proc/sys/net/ipv4/ip_forward")
        .is_some_and(|s| s == "1");

    KernelTuningStatus {
        bbr_enabled: cc == "bbr" || cc == "bbr2" || cc == "bbr3",
        congestion_control: cc,
        available_congestion: avail,
        default_qdisc: qdisc,
        rmem_max,
        wmem_max,
        tcp_fastopen,
        ip_forward,
        quic_buffers_optimal: rmem_max >= 4_194_304 && wmem_max >= 4_194_304,
        can_modify_sysctl: cfg!(target_os = "linux") && is_root_user(),
    }
}

/// Apply BBR + FQ + QUIC UDP buffer tuning (conservative enough for 512MB RAM VPSes
/// so buffers improve Hysteria2/TUIC throughput without risking OOM).
pub fn apply_bbr_and_quic_tuning() -> Result<KernelTuningStatus, String> {
    if !cfg!(target_os = "linux") {
        return Err("Kernel BBR/sysctl tuning is only available on Linux hosts.".into());
    }
    if !is_root_user() {
        return Err("Root privileges are required to modify /etc/sysctl.d/99-concord-server.conf.".into());
    }

    // Attempt to load tcp_bbr kernel module if not built-in
    let _ = Command::new("modprobe").arg("tcp_bbr").output();

    // Scale UDP buffer caps conservatively based on RAM (512MB VPS -> 8MB max, >=1GB -> 16MB max)
    let (mem_total, _, _, _) = read_meminfo();
    let buf_cap = if mem_total > 0 && mem_total <= 768 * 1024 * 1024 {
        8_388_608 // 8 MiB — safe & fast for 512MB VPS
    } else {
        16_777_216 // 16 MiB
    };

    let sysctl_conf = format!(
        "# Managed by concord-server (optimized for BBR + QUIC/Hysteria2/TUIC on low-RAM VPS)\n\
net.core.default_qdisc = fq\n\
net.ipv4.tcp_congestion_control = bbr\n\
net.ipv4.tcp_fastopen = 3\n\
net.ipv4.tcp_mtu_probing = 1\n\
net.ipv4.tcp_slow_start_after_idle = 0\n\
net.core.rmem_max = {buf_cap}\n\
net.core.wmem_max = {buf_cap}\n\
net.core.rmem_default = 262144\n\
net.core.wmem_default = 262144\n\
net.ipv4.udp_rmem_min = 16384\n\
net.ipv4.udp_wmem_min = 16384\n"
    );

    fs::create_dir_all("/etc/sysctl.d")
        .map_err(|e| format!("create /etc/sysctl.d: {e}"))?;
    fs::write("/etc/sysctl.d/99-concord-server.conf", sysctl_conf)
        .map_err(|e| format!("write /etc/sysctl.d/99-concord-server.conf: {e}"))?;

    let out = Command::new("sysctl")
        .arg("-p")
        .arg("/etc/sysctl.d/99-concord-server.conf")
        .output()
        .map_err(|e| format!("run sysctl: {e}"))?;

    if !out.status.success() {
        return Err(format!(
            "sysctl apply reported error: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    Ok(read_kernel_tuning())
}

/// Disable BBR + custom QUIC sysctl overrides and restore Linux default congestion control (cubic/reno).
pub fn disable_bbr_and_quic_tuning() -> Result<KernelTuningStatus, String> {
    if !cfg!(target_os = "linux") {
        return Err("Kernel BBR/sysctl tuning is only available on Linux hosts.".into());
    }
    if !is_root_user() {
        return Err("Root privileges are required to modify kernel sysctl settings.".into());
    }

    let _ = fs::remove_file("/etc/sysctl.d/99-concord-server.conf");
    let _ = fs::remove_file("/etc/modules-load.d/99-concord-bbr.conf");

    let current = read_kernel_tuning();
    let fallback_cc = if current.available_congestion.iter().any(|c| c == "cubic") {
        "cubic".to_string()
    } else if current.available_congestion.iter().any(|c| c == "reno") {
        "reno".to_string()
    } else {
        current
            .available_congestion
            .into_iter()
            .find(|c| !c.starts_with("bbr"))
            .unwrap_or_else(|| "cubic".to_string())
    };

    let out = Command::new("sysctl")
        .arg("-w")
        .arg(format!("net.ipv4.tcp_congestion_control={fallback_cc}"))
        .output()
        .map_err(|e| format!("run sysctl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "failed to switch congestion control to {fallback_cc}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    // Restore standard qdisc and default socket buffer limits (best effort)
    let qdisc_ok = Command::new("sysctl")
        .args(["-w", "net.core.default_qdisc=fq_codel"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !qdisc_ok {
        let _ = Command::new("sysctl")
            .args(["-w", "net.core.default_qdisc=pfifo_fast"])
            .output();
    }
    for kv in [
        "net.core.rmem_max=212992",
        "net.core.wmem_max=212992",
        "net.core.rmem_default=212992",
        "net.core.wmem_default=212992",
    ] {
        let _ = Command::new("sysctl").args(["-w", kv]).output();
    }

    Ok(read_kernel_tuning())
}

pub fn build_firewall_guide(inbounds: &[Inbound], web_port: u16, bind_host: &str) -> FirewallGuide {
    let mut ports = Vec::new();
    let mut ufw_commands = Vec::new();
    let mut nft_commands = Vec::new();
    let mut iptables_commands = Vec::new();
    let mut port_hopping_commands = Vec::new();

    let panel_exposed = bind_host != "127.0.0.1" && bind_host != "::1" && bind_host != "localhost";
    ports.push(PortAuditEntry {
        name: "concord-serverd (Web UI)".into(),
        protocol: "panel".into(),
        listen: bind_host.to_string(),
        port: web_port.to_string(),
        l4_proto: "tcp".into(),
        port_hopping: String::new(),
        exposed: panel_exposed,
    });
    if panel_exposed {
        ufw_commands.push(format!("sudo ufw allow {web_port}/tcp comment 'concord-server panel'"));
        iptables_commands.push(format!(
            "sudo iptables -A INPUT -p tcp --dport {web_port} -j ACCEPT"
        ));
        nft_commands.push(format!("tcp dport {web_port} accept"));
    }

    for inb in inbounds.iter().filter(|i| i.enabled) {
        let l4 = match inb.protocol {
            ProtocolType::Hysteria2 | ProtocolType::Tuic => "udp",
            ProtocolType::Shadowsocks => "tcp+udp",
            ProtocolType::Naive if inb.networks.iter().any(|n| n == "udp") => "tcp+udp",
            _ => "tcp",
        };
        let exposed = inb.listen != "127.0.0.1" && inb.listen != "::1";
        ports.push(PortAuditEntry {
            name: inb.name.clone(),
            protocol: inb.protocol.as_str().to_string(),
            listen: if inb.listen.is_empty() {
                "0.0.0.0".into()
            } else {
                inb.listen.clone()
            },
            port: inb.port.clone(),
            l4_proto: l4.into(),
            port_hopping: inb.port_hopping.clone(),
            exposed,
        });

        if !exposed {
            continue;
        }

        let clean_port = inb.port.trim().replace('-', ":");
        if l4.contains("tcp") {
            ufw_commands.push(format!("sudo ufw allow {clean_port}/tcp comment '{}'", inb.name));
            iptables_commands.push(format!(
                "sudo iptables -A INPUT -p tcp --dport {clean_port} -j ACCEPT"
            ));
            nft_commands.push(format!("tcp dport {} accept", inb.port.trim()));
        }
        if l4.contains("udp") {
            ufw_commands.push(format!("sudo ufw allow {clean_port}/udp comment '{}'", inb.name));
            iptables_commands.push(format!(
                "sudo iptables -A INPUT -p udp --dport {clean_port} -j ACCEPT"
            ));
            nft_commands.push(format!("udp dport {} accept", inb.port.trim()));
        }

        if !inb.port_hopping.trim().is_empty() {
            let hop_colon = inb.port_hopping.trim().replace('-', ":");
            let target_port = inb.port.split([',', '-']).next().unwrap_or("443").trim();
            ufw_commands.push(format!(
                "sudo ufw allow {hop_colon}/udp comment '{}-hop'",
                inb.name
            ));
            iptables_commands.push(format!(
                "sudo iptables -A INPUT -p udp --dport {hop_colon} -j ACCEPT"
            ));
            port_hopping_commands.push(format!(
                "sudo iptables -t nat -A PREROUTING -p udp --dport {hop_colon} -j REDIRECT --to-ports {target_port}"
            ));
            port_hopping_commands.push(format!(
                "sudo ip6tables -t nat -A PREROUTING -p udp --dport {hop_colon} -j REDIRECT --to-ports {target_port}"
            ));
        }
    }

    FirewallGuide {
        ports,
        ufw_commands,
        nft_commands,
        iptables_commands,
        port_hopping_commands,
    }
}

/// Apply iptables NAT REDIRECT rules for configured UDP port hopping ranges.
pub fn apply_port_hopping_rules(inbounds: &[Inbound]) -> Result<Vec<String>, String> {
    if !cfg!(target_os = "linux") || !is_root_user() {
        return Err("Applying UDP port hopping NAT rules requires Linux with root privileges.".into());
    }
    let mut applied = Vec::new();
    for inb in inbounds.iter().filter(|i| i.enabled && !i.port_hopping.trim().is_empty()) {
        let hop_colon = inb.port_hopping.trim().replace('-', ":");
        let target_port = inb.port.split([',', '-']).next().unwrap_or("443").trim();
        for tool in ["iptables", "ip6tables"] {
            if ensure_nat_redirect(tool, &hop_colon, target_port) {
                applied.push(format!("{tool}: udp {hop_colon} -> {target_port}"));
            }
        }
    }
    persist_iptables_if_available();
    Ok(applied)
}

/// Automatically reconcile host firewall rules when an inbound is added, updated, toggled, or deleted.
/// Never opens loopback-only inbounds, and never closes a port still used by another enabled inbound.
pub fn sync_inbound_firewall(
    previous: Option<&Inbound>,
    current: Option<&Inbound>,
    all_enabled_after: &[Inbound],
) -> FirewallActionResult {
    let mut res = FirewallActionResult::default();
    if !cfg!(target_os = "linux") || !is_root_user() {
        return res;
    }

    let backend = detect_firewall_backend();
    res.managed = true;
    res.backend = backend.to_string();

    let prev_specs = previous
        .filter(|i| i.enabled && is_public_listen(&i.listen))
        .map(inbound_port_specs)
        .unwrap_or_default();
    let curr_specs = current
        .filter(|i| i.enabled && is_public_listen(&i.listen))
        .map(inbound_port_specs)
        .unwrap_or_default();

    // Ports still needed by ANY enabled inbound after the change
    let mut active_set: Vec<(String, String)> = Vec::new();
    for inb in all_enabled_after
        .iter()
        .filter(|i| i.enabled && is_public_listen(&i.listen))
    {
        for (proto, port) in inbound_port_specs(inb) {
            if !active_set.iter().any(|x| x.0 == proto && x.1 == port) {
                active_set.push((proto, port));
            }
        }
    }

    // 1. Open new ports
    for (proto, port) in &curr_specs {
        if prev_specs.iter().any(|p| p.0 == *proto && p.1 == *port) {
            continue;
        }
        match open_host_port(backend, proto, port) {
            Ok(()) => {
                res.opened.push(format!("{port}/{proto}"));
                res.cloud_hint = true;
            }
            Err(e) => res.warnings.push(format!("open {port}/{proto}: {e}")),
        }
    }

    // Open NAT redirect if port hopping is configured on current enabled inbound
    if let Some(inb) = current.filter(|i| i.enabled && is_public_listen(&i.listen)) {
        if !inb.port_hopping.trim().is_empty() {
            let hop_colon = inb.port_hopping.trim().replace('-', ":");
            let target_port = inb.port.split([',', '-']).next().unwrap_or("443").trim();
            for tool in ["iptables", "ip6tables"] {
                let _ = ensure_nat_redirect(tool, &hop_colon, target_port);
            }
        }
    }

    // 2. Close removed/disabled ports that are no longer used by any other enabled inbound
    for (proto, port) in &prev_specs {
        if active_set.iter().any(|a| a.0 == *proto && a.1 == *port) {
            continue;
        }
        match close_host_port(backend, proto, port) {
            Ok(()) => {
                res.closed.push(format!("{port}/{proto}"));
                res.cloud_hint = true;
            }
            Err(e) => res.warnings.push(format!("close {port}/{proto}: {e}")),
        }
    }

    // Remove NAT redirect if port hopping was removed/disabled
    if let Some(prev) = previous.filter(|i| i.enabled && !i.port_hopping.trim().is_empty()) {
        let still_hopped = all_enabled_after.iter().any(|i| {
            i.enabled
                && i.port_hopping.trim() == prev.port_hopping.trim()
                && i.port.trim() == prev.port.trim()
        });
        if !still_hopped {
            let hop_colon = prev.port_hopping.trim().replace('-', ":");
            let target_port = prev.port.split([',', '-']).next().unwrap_or("443").trim();
            for tool in ["iptables", "ip6tables"] {
                remove_nat_redirect(tool, &hop_colon, target_port);
            }
        }
    }

    if backend == "iptables" && (!res.opened.is_empty() || !res.closed.is_empty()) {
        persist_iptables_if_available();
    }

    res
}

/// Ensure a single TCP port is open in the active host firewall (ufw / firewalld / iptables).
/// Returns `Ok(Some(backend))` when a firewall rule was applied, or `Ok(None)` if no firewall tool is active.
pub fn ensure_host_tcp_port_open(port: u16) -> Result<Option<String>, String> {
    let backend = detect_firewall_backend();
    if backend == "none" {
        return Ok(None);
    }
    let port_str = port.to_string();
    open_host_port(backend, "tcp", &port_str)?;
    if backend == "iptables" {
        persist_iptables_if_available();
    }
    Ok(Some(backend.to_string()))
}

fn is_public_listen(listen: &str) -> bool {
    let l = listen.trim();
    l != "127.0.0.1" && l != "::1" && l != "localhost"
}

fn inbound_port_specs(inb: &Inbound) -> Vec<(String, String)> {
    let mut specs = Vec::new();
    let port = inb.port.trim().to_string();
    if port.is_empty() {
        return specs;
    }
    match inb.protocol {
        ProtocolType::Hysteria2 | ProtocolType::Tuic => {
            specs.push(("udp".into(), port));
        }
        ProtocolType::Shadowsocks => {
            specs.push(("tcp".into(), port.clone()));
            if inb.udp {
                specs.push(("udp".into(), port));
            }
        }
        ProtocolType::Naive if inb.networks.iter().any(|n| n == "udp") => {
            specs.push(("tcp".into(), port.clone()));
            specs.push(("udp".into(), port));
        }
        _ => {
            specs.push(("tcp".into(), port));
        }
    }
    if !inb.port_hopping.trim().is_empty() {
        specs.push(("udp".into(), inb.port_hopping.trim().to_string()));
    }
    specs
}

fn detect_firewall_backend() -> &'static str {
    if let Ok(out) = Command::new("ufw").arg("status").output() {
        if out.status.success()
            && String::from_utf8_lossy(&out.stdout).contains("Status: active")
        {
            return "ufw";
        }
    }
    if let Ok(out) = Command::new("firewall-cmd").arg("--state").output() {
        if out.status.success()
            && String::from_utf8_lossy(&out.stdout).trim() == "running"
        {
            return "firewalld";
        }
    }
    if Command::new("iptables").arg("--version").output().is_ok() {
        return "iptables";
    }
    "none"
}

fn open_host_port(backend: &str, proto: &str, port: &str) -> Result<(), String> {
    let colon_port = port.replace('-', ":");
    match backend {
        "ufw" => {
            let out = Command::new("ufw")
                .args(["allow", &format!("{colon_port}/{proto}")])
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        }
        "firewalld" => {
            for permanent in [false, true] {
                let mut cmd = Command::new("firewall-cmd");
                if permanent {
                    cmd.arg("--permanent");
                }
                let out = cmd
                    .arg(format!("--add-port={port}/{proto}"))
                    .output()
                    .map_err(|e| e.to_string())?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
                }
            }
            Ok(())
        }
        "iptables" => {
            for tool in ["iptables", "ip6tables"] {
                let exists = Command::new(tool)
                    .args(["-C", "INPUT", "-p", proto, "--dport", &colon_port, "-j", "ACCEPT"])
                    .output()
                    .is_ok_and(|o| o.status.success());
                if !exists {
                    // Insert at top of INPUT (-I INPUT 1) so it precedes any default REJECT/DROP rule (e.g. Oracle Ubuntu images!)
                    let _ = Command::new(tool)
                        .args(["-I", "INPUT", "1", "-p", proto, "--dport", &colon_port, "-j", "ACCEPT"])
                        .output();
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn close_host_port(backend: &str, proto: &str, port: &str) -> Result<(), String> {
    let colon_port = port.replace('-', ":");
    match backend {
        "ufw" => {
            let out = Command::new("ufw")
                .args(["delete", "allow", &format!("{colon_port}/{proto}")])
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        }
        "firewalld" => {
            for permanent in [false, true] {
                let mut cmd = Command::new("firewall-cmd");
                if permanent {
                    cmd.arg("--permanent");
                }
                let _ = cmd.arg(format!("--remove-port={port}/{proto}")).output();
            }
            Ok(())
        }
        "iptables" => {
            for tool in ["iptables", "ip6tables"] {
                // Remove all matching duplicates cleanly
                for _ in 0..4 {
                    let ok = Command::new(tool)
                        .args(["-D", "INPUT", "-p", proto, "--dport", &colon_port, "-j", "ACCEPT"])
                        .output()
                        .is_ok_and(|o| o.status.success());
                    if !ok {
                        break;
                    }
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn ensure_nat_redirect(tool: &str, hop_colon: &str, target_port: &str) -> bool {
    let exists = Command::new(tool)
        .args([
            "-t", "nat", "-C", "PREROUTING", "-p", "udp", "--dport", hop_colon,
            "-j", "REDIRECT", "--to-ports", target_port,
        ])
        .output()
        .is_ok_and(|o| o.status.success());
    if exists {
        return false;
    }
    Command::new(tool)
        .args([
            "-t", "nat", "-A", "PREROUTING", "-p", "udp", "--dport", hop_colon,
            "-j", "REDIRECT", "--to-ports", target_port,
        ])
        .output()
        .is_ok_and(|o| o.status.success())
}

fn remove_nat_redirect(tool: &str, hop_colon: &str, target_port: &str) {
    for _ in 0..4 {
        let ok = Command::new(tool)
            .args([
                "-t", "nat", "-D", "PREROUTING", "-p", "udp", "--dport", hop_colon,
                "-j", "REDIRECT", "--to-ports", target_port,
            ])
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            break;
        }
    }
}

fn persist_iptables_if_available() {
    let _ = Command::new("netfilter-persistent").arg("save").output();
}

fn read_trimmed(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_uptime() -> u64 {
    read_trimmed("/proc/uptime")
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map(|v| v as u64)
        .unwrap_or(0)
}

fn read_loadavg() -> [f64; 3] {
    if let Some(s) = read_trimmed("/proc/loadavg") {
        let parts: Vec<f64> = s
            .split_whitespace()
            .take(3)
            .filter_map(|p| p.parse::<f64>().ok())
            .collect();
        if parts.len() == 3 {
            return [parts[0], parts[1], parts[2]];
        }
    }
    [0.0, 0.0, 0.0]
}

fn read_meminfo() -> (u64, u64, u64, u64) {
    let Ok(content) = fs::read_to_string("/proc/meminfo") else {
        return (0, 0, 0, 0);
    };
    let mut mem_total = 0u64;
    let mut mem_avail = 0u64;
    let mut mem_free = 0u64;
    let mut swap_total = 0u64;
    let mut swap_free = 0u64;

    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(val) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        let bytes = val * 1024;
        match key {
            "MemTotal:" => mem_total = bytes,
            "MemAvailable:" => mem_avail = bytes,
            "MemFree:" => mem_free = bytes,
            "SwapTotal:" => swap_total = bytes,
            "SwapFree:" => swap_free = bytes,
            _ => {}
        }
    }
    if mem_avail == 0 {
        mem_avail = mem_free;
    }
    (mem_total, mem_avail, swap_total, swap_free)
}

fn read_net_dev() -> (u64, u64) {
    let Ok(content) = fs::read_to_string("/proc/net/dev") else {
        return (0, 0);
    };
    let mut rx = 0u64;
    let mut tx = 0u64;
    for line in content.lines().skip(2) {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        if iface.trim() == "lo" {
            continue;
        }
        let cols: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|c| c.parse::<u64>().ok())
            .collect();
        if cols.len() >= 9 {
            rx = rx.saturating_add(cols[0]);
            tx = tx.saturating_add(cols[8]);
        }
    }
    (rx, tx)
}

fn is_root_user() -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::geteuid() == 0 }
    }
    #[cfg(not(unix))]
    {
        false
    }
}
