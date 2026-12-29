use std::fs;
use std::path::PathBuf;
use std::sync::RwLock;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::generate_random_secret;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ProtocolType {
    Vless,
    Hysteria2,
    Tuic,
    Anytls,
    Trojan,
    Shadowsocks,
    Vmess,
    Naive,
}

impl ProtocolType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProtocolType::Vless => "vless",
            ProtocolType::Hysteria2 => "hysteria2",
            ProtocolType::Tuic => "tuic",
            ProtocolType::Anytls => "anytls",
            ProtocolType::Trojan => "trojan",
            ProtocolType::Shadowsocks => "shadowsocks",
            ProtocolType::Vmess => "vmess",
            ProtocolType::Naive => "naive",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundUser {
    pub username: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uuid: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub flow: String,
    #[serde(default)]
    pub alter_id: u16,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RealityConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub dest: String,
    #[serde(default, rename = "serverNames")]
    pub server_names: Vec<String>,
    #[serde(default, rename = "privateKey")]
    pub private_key: String,
    #[serde(default, rename = "publicKey")]
    pub public_key: String,
    #[serde(default, rename = "shortIds")]
    pub short_ids: Vec<String>,
    #[serde(default, rename = "maxTimeDifference")]
    pub max_time_difference: i64,
    #[serde(default)]
    pub fingerprint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShadowTlsConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_shadow_tls_version")]
    pub version: u8,
    #[serde(default)]
    pub password: String,
    #[serde(default, rename = "handshakeDest")]
    pub handshake_dest: String,
    #[serde(default, rename = "strictMode")]
    pub strict_mode: bool,
}

fn default_shadow_tls_version() -> u8 {
    3
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Inbound {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub remark: String,
    pub protocol: ProtocolType,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Address family label: "ipv4" (default) or "ipv6"
    #[serde(default = "default_ip_family", rename = "ipFamily")]
    pub ip_family: String,
    #[serde(default = "default_listen")]
    pub listen: String,
    /// Single port (e.g. "443") or port range (e.g. "20000-20010")
    pub port: String,
    /// Optional UDP port hopping range advertised to clients & used by iptables helper (e.g. "20000-20050")
    #[serde(default, rename = "portHopping")]
    pub port_hopping: String,
    /// Optional external host override for share links (falls back to global public_host)
    #[serde(default, rename = "publicHost")]
    pub public_host: String,
    /// Managed certificate domain name (maps to certs/<domain>/fullchain.pem inside concord home)
    #[serde(default, rename = "tlsDomain")]
    pub tls_domain: String,
    /// Effective client TLS SNI / serverName (especially for wildcard certs where tlsDomain is the cert key)
    #[serde(default, rename = "tlsSni")]
    pub tls_sni: String,
    #[serde(default, rename = "tlsEnabled")]
    pub tls_enabled: bool,
    #[serde(default, rename = "skipCertVerify")]
    pub skip_cert_verify: bool,
    #[serde(default, rename = "alpn")]
    pub alpn: Vec<String>,
    /// Transport: "", "tcp", "ws", "grpc", "xhttp"
    #[serde(default)]
    pub transport: String,
    #[serde(default, rename = "wsPath")]
    pub ws_path: String,
    #[serde(default, rename = "grpcServiceName")]
    pub grpc_service_name: String,
    #[serde(default, rename = "xhttpPath")]
    pub xhttp_path: String,
    #[serde(default, rename = "xhttpHost")]
    pub xhttp_host: String,
    #[serde(default, rename = "xhttpMode")]
    pub xhttp_mode: String,
    #[serde(default)]
    pub reality: Option<RealityConfig>,
    /// Shadowsocks cipher & master password
    #[serde(default)]
    pub cipher: String,
    #[serde(default)]
    pub password: String,
    #[serde(default = "default_true")]
    pub udp: bool,
    #[serde(default, rename = "shadowTls")]
    pub shadow_tls: Option<ShadowTlsConfig>,
    /// Hysteria2 specific
    #[serde(default)]
    pub obfs: String,
    #[serde(default, rename = "obfsPassword")]
    pub obfs_password: String,
    #[serde(default, rename = "upMbps")]
    pub up_mbps: String,
    #[serde(default, rename = "downMbps")]
    pub down_mbps: String,
    #[serde(default, rename = "ignoreClientBandwidth")]
    pub ignore_client_bandwidth: bool,
    #[serde(default)]
    pub masquerade: String,
    /// TUIC / Naive / Hysteria2 QUIC congestion control
    #[serde(default, rename = "congestionController")]
    pub congestion_controller: String,
    #[serde(default, rename = "bbrProfile")]
    pub bbr_profile: String,
    /// AnyTLS padding scheme
    #[serde(default, rename = "paddingScheme")]
    pub padding_scheme: String,
    /// Naive networks ("tcp", "udp")
    #[serde(default)]
    pub networks: Vec<String>,
    /// Allow plain unencrypted inbound (e.g. VMess behind 127.0.0.1 Cloudflare Tunnel)
    #[serde(default, rename = "allowInsecure")]
    pub allow_insecure: bool,
    #[serde(default)]
    pub users: Vec<InboundUser>,
    #[serde(rename = "createdAt")]
    pub created_at: DateTime<Utc>,
    #[serde(rename = "updatedAt")]
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedCert {
    /// Unique certificate storage key (directory name under `certs/<id>/`).
    /// Legacy records without `id` fall back to `domain`.
    #[serde(default)]
    pub id: String,
    pub domain: String,
    /// "acme-http" | "acme-dns" | "local-sync" | "manual" | "self-signed"
    pub provider: String,
    #[serde(default, rename = "dnsProvider")]
    pub dns_provider: String,
    #[serde(default = "default_true", rename = "autoRenew")]
    pub auto_renew: bool,
    #[serde(default)]
    pub email: String,
    /// For "local-sync": host filesystem paths managed by external tools (e.g. 1Panel, Nginx, Certbot)
    #[serde(default, rename = "sourceCertPath")]
    pub source_cert_path: String,
    #[serde(default, rename = "sourceKeyPath")]
    pub source_key_path: String,
    #[serde(rename = "createdAt")]
    pub created_at: DateTime<Utc>,
    #[serde(default, rename = "lastRenewedAt")]
    pub last_renewed_at: Option<DateTime<Utc>>,
    #[serde(default, rename = "lastError")]
    pub last_error: String,
}

impl ManagedCert {
    pub fn storage_key(&self) -> &str {
        if self.id.trim().is_empty() {
            &self.domain
        } else {
            &self.id
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpstreamProxyConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_upstream_name")]
    pub name: String,
    /// "socks5" or "http"
    #[serde(default = "default_upstream_type", rename = "proxyType")]
    pub proxy_type: String,
    #[serde(default = "default_loopback")]
    pub server: String,
    #[serde(default = "default_warp_port")]
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// Domain suffixes routed via this upstream proxy (e.g. openai.com, claude.ai)
    #[serde(default)]
    pub domains: Vec<String>,
}

impl Default for UpstreamProxyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            name: default_upstream_name(),
            proxy_type: default_upstream_type(),
            server: default_loopback(),
            port: default_warp_port(),
            username: String::new(),
            password: String::new(),
            domains: vec![
                "openai.com".into(),
                "chatgpt.com".into(),
                "claude.ai".into(),
                "anthropic.com".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingConfig {
    /// Prevent SSRF / loopback abuse through proxy inbounds
    #[serde(default = "default_true", rename = "blockPrivateIps")]
    pub block_private_ips: bool,
    /// Block outbound SMTP ports (25, 465, 587) to protect VPS IP reputation
    #[serde(default = "default_true", rename = "blockSmtp")]
    pub block_smtp: bool,
    /// Optional upstream proxy chain (e.g. local Cloudflare WARP SOCKS5)
    #[serde(default, rename = "upstreamProxy")]
    pub upstream_proxy: UpstreamProxyConfig,
    /// Extra Concord/Mihomo rules appended before MATCH,DIRECT
    #[serde(default, rename = "customRules")]
    pub custom_rules: Vec<String>,
}

impl Default for RoutingConfig {
    fn default() -> Self {
        Self {
            block_private_ips: true,
            block_smtp: true,
            upstream_proxy: UpstreamProxyConfig::default(),
            custom_rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerSettings {
    #[serde(default = "default_server_name", rename = "serverName")]
    pub server_name: String,
    /// Public IP or primary domain used in generated share links & subscriptions
    #[serde(default, rename = "publicHost")]
    pub public_host: String,
    /// Applied managed certificate key (ManagedCert.domain) when locked via one-click cert apply
    #[serde(default, rename = "appliedCertDomain")]
    pub applied_cert_domain: String,
    /// Applied effective domain locked across panel, subscriptions, and TLS inbounds
    #[serde(default, rename = "appliedDomain")]
    pub applied_domain: String,
    /// Panel HTTPS mode chosen in Web/CLI: "" = auto (applied cert if any,
    /// else self-signed), "self-signed", "cert", "off" (reverse proxy).
    /// Env CONCORD_PANEL_TLS, when explicitly set, overrides this.
    #[serde(default, rename = "panelTlsMode")]
    pub panel_tls_mode: String,
    /// Managed cert domain for panel HTTPS when panel_tls_mode = "cert"
    #[serde(default, rename = "panelTlsDomain")]
    pub panel_tls_domain: String,
    #[serde(default = "default_log_level", rename = "logLevel")]
    pub log_level: String,
    #[serde(default = "default_true")]
    pub ipv6: bool,
    #[serde(default = "default_true", rename = "subEnabled")]
    pub sub_enabled: bool,
    /// Allow plain HTTP GET on /sub/<token> even while panel stays on HTTPS (no-domain fallback, default false)
    #[serde(default, rename = "subAllowHttp")]
    pub sub_allow_http: bool,
    #[serde(default = "default_sub_token", rename = "subToken")]
    pub sub_token: String,
    /// Automatically open/close host firewall ports when adding/toggling/deleting inbounds
    #[serde(default = "default_true", rename = "autoManageFirewall")]
    pub auto_manage_firewall: bool,
    /// Automatically check and self-upgrade panel binary on native systemd installs (default: true)
    #[serde(default = "default_true", rename = "autoUpdatePanel")]
    pub auto_update_panel: bool,
    /// Automatically check and upgrade persisted Concord core from upstream releases
    #[serde(default, rename = "autoUpdateCore")]
    pub auto_update_core: bool,
    #[serde(default = "default_update_hours", rename = "autoUpdateIntervalHours")]
    pub auto_update_interval_hours: u32,
    #[serde(default, rename = "updateMirror")]
    pub update_mirror: String,
    #[serde(default, rename = "updateProxy")]
    pub update_proxy: String,
    #[serde(default)]
    pub routing: RoutingConfig,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            server_name: default_server_name(),
            public_host: String::new(),
            applied_cert_domain: String::new(),
            applied_domain: String::new(),
            panel_tls_mode: String::new(),
            panel_tls_domain: String::new(),
            log_level: default_log_level(),
            ipv6: true,
            sub_enabled: true,
            sub_allow_http: false,
            sub_token: default_sub_token(),
            auto_manage_firewall: true,
            auto_update_panel: true,
            auto_update_core: false,
            auto_update_interval_hours: default_update_hours(),
            update_mirror: String::new(),
            update_proxy: String::new(),
            routing: RoutingConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrafficTotals {
    #[serde(rename = "uploadBytes")]
    pub upload_bytes: u64,
    #[serde(rename = "downloadBytes")]
    pub download_bytes: u64,
    #[serde(default, rename = "updatedAt")]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StoreData {
    #[serde(default)]
    pub settings: ServerSettings,
    #[serde(default)]
    pub inbounds: Vec<Inbound>,
    #[serde(default)]
    pub certs: Vec<ManagedCert>,
    #[serde(default)]
    pub traffic: TrafficTotals,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckWarning {
    pub level: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckResult {
    pub ok: bool,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub warnings: Vec<CheckWarning>,
}

pub struct Store {
    path: PathBuf,
    data: RwLock<StoreData>,
}

impl Store {
    pub fn new(state_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&state_dir).map_err(|e| format!("create state dir: {e}"))?;
        let path = state_dir.join("store.json");
        let data = if path.exists() {
            let raw = fs::read_to_string(&path).map_err(|e| format!("read store.json: {e}"))?;
            serde_json::from_str::<StoreData>(&raw)
                .map_err(|e| format!("parse store.json: {e}"))?
        } else {
            let initial = StoreData::default();
            atomic_write_json(&path, &initial)?;
            initial
        };

        Ok(Self {
            path,
            data: RwLock::new(data),
        })
    }

    pub fn snapshot(&self) -> StoreData {
        self.data.read().unwrap().clone()
    }

    pub fn update<F, R>(&self, f: F) -> Result<R, String>
    where
        F: FnOnce(&mut StoreData) -> Result<R, String>,
    {
        let mut guard = self.data.write().unwrap();
        let mut draft = guard.clone();
        let res = f(&mut draft)?;
        atomic_write_json(&self.path, &draft)?;
        *guard = draft;
        Ok(res)
    }

    pub fn restore(&self, incoming: StoreData) -> Result<(), String> {
        let mut guard = self.data.write().unwrap();
        atomic_write_json(&self.path, &incoming)?;
        *guard = incoming;
        Ok(())
    }

    pub fn add_traffic(&self, up_delta: u64, down_delta: u64) {
        if up_delta == 0 && down_delta == 0 {
            return;
        }
        let mut guard = self.data.write().unwrap();
        guard.traffic.upload_bytes = guard.traffic.upload_bytes.saturating_add(up_delta);
        guard.traffic.download_bytes = guard.traffic.download_bytes.saturating_add(down_delta);
        guard.traffic.updated_at = Some(Utc::now());
        let _ = atomic_write_json(&self.path, &guard);
    }

    pub fn reset_traffic(&self) -> Result<(), String> {
        self.update(|d| {
            d.traffic = TrafficTotals {
                upload_bytes: 0,
                download_bytes: 0,
                updated_at: Some(Utc::now()),
            };
            Ok(())
        })
    }
}

pub fn new_id() -> String {
    generate_random_secret(10).to_ascii_lowercase()
}

fn atomic_write_json(path: &PathBuf, data: &StoreData) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(data).map_err(|e| format!("serialize store: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("write temp store: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| format!("commit store.json: {e}"))?;
    Ok(())
}

fn default_true() -> bool {
    true
}
fn default_listen() -> String {
    "0.0.0.0".to_string()
}
fn default_ip_family() -> String {
    "ipv4".to_string()
}
fn default_server_name() -> String {
    "Concord Node".to_string()
}
fn default_log_level() -> String {
    "warning".to_string()
}
fn default_sub_token() -> String {
    generate_random_secret(28)
}
fn default_upstream_name() -> String {
    "WARP-OUT".to_string()
}
fn default_upstream_type() -> String {
    "socks5".to_string()
}
fn default_loopback() -> String {
    "127.0.0.1".to_string()
}
fn default_warp_port() -> u16 {
    40000
}
fn default_update_hours() -> u32 {
    24
}
