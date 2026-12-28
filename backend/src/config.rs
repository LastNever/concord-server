use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub version: String,
    pub bind_host: String,
    pub web_port: u16,
    pub base_path: String,
    pub web_secret: String,
    pub no_auth: bool,
    pub data_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub state_dir: PathBuf,
    pub concord_dir: PathBuf,
    pub certs_dir: PathBuf,
    pub seed_dir: Option<PathBuf>,
    pub musl_dir: Option<PathBuf>,
    /// Explicit override via CONCORD_BIN; when None, uses persisted `<data_dir>/bin/concord-core`.
    pub concord_bin_override: Option<String>,
    pub core_addr: String,
    pub worker_threads: usize,
    /// Panel TLS mode: "off" (plain HTTP, e.g. behind a reverse proxy),
    /// "self-signed" (generated + persisted automatically), "file"
    /// (operator-provided cert/key PEM paths), or "cert" (a managed
    /// certificate from the panel cert store, selected by
    /// CONCORD_PANEL_TLS_DOMAIN — e.g. a 1Panel cert linked via local-sync).
    /// Cert/key files are hot-reloaded when they change on disk, so ACME
    /// renewal or external sync swaps in the new cert without a restart.
    /// Native TLS means small VPSes
    /// need no separate reverse proxy just to serve the panel over HTTPS.
    pub panel_tls_mode: String,
    /// True when CONCORD_PANEL_TLS was explicitly set (overrides Web/CLI setting)
    pub panel_tls_env_explicit: bool,
    pub panel_tls_domain: String,
    pub panel_tls_cert: Option<PathBuf>,
    pub panel_tls_key: Option<PathBuf>,
}

impl AppConfig {
    pub fn load_from_env(version: &str) -> Self {
        let bind_host = env_non_empty("CONCORD_SERVER_BIND")
            .unwrap_or_else(|| "0.0.0.0".to_string());

        let web_port = env_non_empty("CONCORD_SERVER_PORT")
            .or_else(|| env_non_empty("CONCORD_WEB_PORT"))
            .and_then(|v| v.parse::<u16>().ok())
            .filter(|&p| p > 0)
            .unwrap_or(2053);

        let raw_path = env_non_empty("CONCORD_SERVER_PATH")
            .or_else(|| env_non_empty("CONCORD_WEB_PATH"))
            .unwrap_or_default();
        let base_path = normalize_base_path(&raw_path);

        let web_secret = env_non_empty("CONCORD_WEB_SECRET")
            .or_else(|| env_non_empty("CONCORD_SERVER_SECRET"))
            .unwrap_or_default();

        let no_auth = env_bool("CONCORD_NO_AUTH", false);

        let data_dir = env_non_empty("CONCORD_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                if cfg!(unix) && std::path::Path::new("/var/lib/concord-server").exists() {
                    PathBuf::from("/var/lib/concord-server")
                } else {
                    PathBuf::from("./data")
                }
            });

        let bin_dir = data_dir.join("bin");
        let state_dir = data_dir.join("state");
        let concord_dir = data_dir.join("concord");
        let certs_dir = concord_dir.join("certs");

        let seed_dir = env_non_empty("CONCORD_SEED_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                let p = PathBuf::from("/usr/local/share/concord-server/seed");
                p.is_dir().then_some(p)
            });

        let musl_dir = env_non_empty("CONCORD_MUSL_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                let p = PathBuf::from("/usr/local/lib/concord-server/musl");
                p.is_dir().then_some(p)
            });

        let concord_bin_override = env_non_empty("CONCORD_BIN");

        let core_addr = env_non_empty("CONCORD_CORE_ADDR")
            .unwrap_or_else(|| "127.0.0.1:19099".to_string());

        let worker_threads = env_non_empty("CONCORD_SERVER_WORKERS")
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&n| (1..=16).contains(&n))
            .unwrap_or(2);

        let panel_tls_env_explicit = env_non_empty("CONCORD_PANEL_TLS").is_some();
        let panel_tls_mode = env_non_empty("CONCORD_PANEL_TLS")
            .map(|v| v.to_ascii_lowercase())
            .filter(|v| ["off", "self-signed", "file", "cert"].contains(&v.as_str()))
            .unwrap_or_else(|| "off".to_string());
        let panel_tls_domain =
            env_non_empty("CONCORD_PANEL_TLS_DOMAIN").unwrap_or_default();
        let panel_tls_cert = env_non_empty("CONCORD_PANEL_TLS_CERT").map(PathBuf::from);
        let panel_tls_key = env_non_empty("CONCORD_PANEL_TLS_KEY").map(PathBuf::from);

        Self {
            version: version.to_string(),
            bind_host,
            web_port,
            base_path,
            web_secret,
            no_auth,
            data_dir,
            bin_dir,
            state_dir,
            concord_dir,
            certs_dir,
            seed_dir,
            musl_dir,
            concord_bin_override,
            core_addr,
            worker_threads,
            panel_tls_mode,
            panel_tls_env_explicit,
            panel_tls_domain,
            panel_tls_cert,
            panel_tls_key,
        }
    }

    pub fn persisted_core_path(&self) -> PathBuf {
        if cfg!(windows) {
            self.bin_dir.join("concord-core.exe")
        } else {
            self.bin_dir.join("concord-core")
        }
    }

    pub fn persisted_version_path(&self) -> PathBuf {
        self.bin_dir.join("concord-version")
    }

    pub fn active_core_binary(&self) -> PathBuf {
        if let Some(ov) = &self.concord_bin_override {
            return PathBuf::from(ov);
        }
        let persisted = self.persisted_core_path();
        if persisted.is_file() {
            return persisted;
        }
        if cfg!(windows) {
            PathBuf::from("concord.exe")
        } else {
            PathBuf::from("concord")
        }
    }

    pub fn panel_tls_enabled(&self) -> bool {
        self.panel_tls_mode != "off"
    }

    pub fn bind_addr(&self) -> String {
        if self.bind_host.contains(':') && !self.bind_host.starts_with('[') {
            format!("[{}]:{}", self.bind_host, self.web_port)
        } else {
            format!("{}:{}", self.bind_host, self.web_port)
        }
    }
}

pub fn normalize_base_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("/{}", trimmed)
    }
}

fn env_non_empty(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn env_bool(key: &str, default: bool) -> bool {
    match env::var(key) {
        Ok(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"),
        Err(_) => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_base_path() {
        assert_eq!(normalize_base_path(""), "");
        assert_eq!(normalize_base_path("/"), "");
        assert_eq!(normalize_base_path("panel"), "/panel");
        assert_eq!(normalize_base_path("/secret/path/"), "/secret/path");
    }
}
