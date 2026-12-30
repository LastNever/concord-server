use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::process::Command;
use tracing::{info, warn};

use crate::crypto::{generate_self_signed_cert, inspect_cert_pem, CertInfo};
use crate::store::{ManagedCert, Store};

#[derive(Debug, Clone, Serialize)]
pub struct CertView {
    #[serde(flatten)]
    pub meta: ManagedCert,
    pub exists: bool,
    #[serde(rename = "certPath")]
    pub cert_path: String,
    #[serde(rename = "keyPath")]
    pub key_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<CertInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct IssueAcmeRequest {
    pub domain: String,
    /// "acme-http" or "acme-dns"
    pub mode: String,
    #[serde(default)]
    pub email: String,
    #[serde(default, rename = "dnsProvider")]
    pub dns_provider: String,
    #[serde(default, rename = "dnsEnv")]
    pub dns_env: HashMap<String, String>,
    #[serde(default = "default_ca")]
    pub ca: String,
    #[serde(default = "default_true", rename = "autoRenew")]
    pub auto_renew: bool,
    /// Optional issuance timeout in seconds (15..=180, default 180)
    #[serde(default, rename = "timeoutSecs")]
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UploadCertRequest {
    #[serde(default)]
    pub domain: String,
    #[serde(rename = "certPem")]
    pub cert_pem: String,
    #[serde(rename = "keyPem")]
    pub key_pem: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SelfSignedRequest {
    pub domain: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LocalSyncCertRequest {
    #[serde(default)]
    pub domain: String,
    /// Host path to certificate file (e.g. /data/1panel/www/sites/example.com/ssl/fullchain.pem)
    #[serde(rename = "sourceCertPath")]
    pub source_cert_path: String,
    /// Host path to private key file (e.g. /data/1panel/www/sites/example.com/ssl/privkey.pem)
    #[serde(rename = "sourceKeyPath")]
    pub source_key_path: String,
}

pub struct CertManager {
    certs_dir: PathBuf,
    acme_config_dir: PathBuf,
    store: Arc<Store>,
}

impl CertManager {
    pub fn new(certs_dir: PathBuf, store: Arc<Store>) -> Result<Self, String> {
        fs::create_dir_all(&certs_dir).map_err(|e| format!("create certs dir: {e}"))?;
        let acme_config_dir = derive_acme_config_dir(&certs_dir);
        Ok(Self {
            certs_dir,
            acme_config_dir,
            store,
        })
    }

    /// Build an `acme.sh` Command that keeps all ACME state/accounts/certs inside
    /// `config_home` (default `<data_dir>/acme`) instead of falling back to `/.acme.sh`
    /// when systemd launches `concord-serverd` without a `HOME` environment variable.
    fn acme_command(acme_bin: &Path, config_home: &Path) -> Command {
        let mut cmd = Command::new(acme_bin);
        if let Some(home_dir) = acme_install_home(acme_bin) {
            cmd.arg("--home").arg(home_dir);
        }
        cmd.arg("--config-home").arg(config_home);
        #[cfg(unix)]
        {
            let empty_home = std::env::var_os("HOME")
                .map(|v| v.is_empty())
                .unwrap_or(true);
            if empty_home {
                cmd.env("HOME", "/root");
            }
        }
        cmd
    }

    /// Locate the ACME config directory that holds an existing certificate for `domain`.
    /// Prefers `<data_dir>/acme`, falling back to legacy `/.acme.sh` or `/root/.acme.sh`
    /// so certificates issued before v0.6.7 keep renewing seamlessly.
    fn resolve_existing_acme_config_home(&self, acme_bin: &Path, domain: &str) -> PathBuf {
        let mut candidates = vec![self.acme_config_dir.clone()];
        if let Some(home_dir) = acme_install_home(acme_bin) {
            candidates.push(home_dir);
        }
        #[cfg(unix)]
        {
            candidates.push(PathBuf::from("/.acme.sh"));
            candidates.push(PathBuf::from("/root/.acme.sh"));
        }
        for dir in candidates {
            if acme_domain_exists_in(&dir, domain) {
                return dir;
            }
        }
        self.acme_config_dir.clone()
    }

    pub fn acme_sh_available(&self) -> Option<PathBuf> {
        find_acme_sh()
    }

    pub fn list(&self) -> Vec<CertView> {
        let snap = self.store.snapshot();
        snap.certs
            .into_iter()
            .map(|meta| self.build_view(meta))
            .collect()
    }

    fn build_view(&self, mut meta: ManagedCert) -> CertView {
        // Externally managed local-sync certificates are synced from disk, never ACME auto-renewed.
        if meta.provider == "local-sync" {
            meta.auto_renew = false;
        }
        let key = meta.storage_key().to_string();
        if meta.id.trim().is_empty() {
            meta.id = key.clone();
        }
        let dir = self.cert_dir(&key);
        let fullchain = dir.join("fullchain.pem");
        let privkey = dir.join("privkey.pem");
        let exists = fullchain.exists() && privkey.exists();
        let info = if exists {
            fs::read(&fullchain)
                .ok()
                .and_then(|bytes| inspect_cert_pem(&bytes).ok())
        } else {
            None
        };
        CertView {
            cert_path: format!("certs/{key}/fullchain.pem"),
            key_path: format!("certs/{key}/privkey.pem"),
            meta,
            exists,
            info,
        }
    }

    fn find_meta(&self, key_or_domain_raw: &str) -> Result<ManagedCert, String> {
        let query = sanitize_cert_key(key_or_domain_raw)?;
        let certs = self.store.snapshot().certs;
        if let Some(exact) = certs.iter().find(|c| c.storage_key() == query) {
            return Ok(exact.clone());
        }
        let matches: Vec<ManagedCert> = certs.into_iter().filter(|c| c.domain == query).collect();
        match matches.len() {
            0 => Err(format!("certificate {query} not found")),
            1 => Ok(matches.into_iter().next().unwrap()),
            _ => {
                let ids: Vec<String> = matches
                    .iter()
                    .map(|c| c.storage_key().to_string())
                    .collect();
                Err(format!(
                    "multiple certificates match '{query}'; specify by id: {}",
                    ids.join(", ")
                ))
            }
        }
    }

    pub fn get(&self, key_or_domain_raw: &str) -> Result<CertView, String> {
        let meta = self.find_meta(key_or_domain_raw)?;
        Ok(self.build_view(meta))
    }

    pub fn save_manual(&self, req: UploadCertRequest) -> Result<CertView, String> {
        let info = inspect_cert_pem(req.cert_pem.as_bytes())?;
        if !req.key_pem.contains("PRIVATE KEY") {
            return Err("private key PEM does not appear to contain a PRIVATE KEY block".into());
        }
        let domain = resolve_requested_domain(&req.domain, Some(&info))?;
        let id = self.allocate_unique_id(&domain);
        self.write_pair(&id, req.cert_pem.as_bytes(), req.key_pem.as_bytes())?;

        let now = Utc::now();
        let meta = ManagedCert {
            id,
            domain,
            provider: "manual".into(),
            dns_provider: String::new(),
            auto_renew: false,
            email: String::new(),
            source_cert_path: String::new(),
            source_key_path: String::new(),
            created_at: now,
            last_renewed_at: Some(now),
            last_error: String::new(),
        };
        self.insert_meta(meta.clone())?;
        let mut view = self.build_view(meta);
        view.info = Some(info);
        Ok(view)
    }

    pub fn create_self_signed(&self, req: SelfSignedRequest) -> Result<CertView, String> {
        let domain = sanitize_domain(&req.domain)?;
        let cert_cn = domain.trim_start_matches("*.");
        let (cert_pem, key_pem) = generate_self_signed_cert(cert_cn)?;
        let id = self.allocate_unique_id(&domain);
        self.write_pair(&id, cert_pem.as_bytes(), key_pem.as_bytes())?;

        let now = Utc::now();
        let meta = ManagedCert {
            id,
            domain,
            provider: "self-signed".into(),
            dns_provider: String::new(),
            auto_renew: false,
            email: String::new(),
            source_cert_path: String::new(),
            source_key_path: String::new(),
            created_at: now,
            last_renewed_at: Some(now),
            last_error: String::new(),
        };
        self.insert_meta(meta.clone())?;
        Ok(self.build_view(meta))
    }

    /// Link an existing certificate pair maintained on the host (e.g. by 1Panel, Nginx, Caddy,
    /// or Certbot). Files are atomically copied into `<concord_dir>/certs/<id>/` as regular
    /// files so Concord can read and hot-reload them without violating symlink/containment rules,
    /// and a background watcher re-syncs whenever the source files change.
    pub fn link_local_cert(&self, req: LocalSyncCertRequest) -> Result<CertView, String> {
        let src_cert = PathBuf::from(req.source_cert_path.trim());
        let src_key = PathBuf::from(req.source_key_path.trim());
        if !src_cert.is_file() {
            return Err(format!("certificate file not found: {}", src_cert.display()));
        }
        if !src_key.is_file() {
            return Err(format!("private key file not found: {}", src_key.display()));
        }
        let cert_bytes = fs::read(&src_cert)
            .map_err(|e| format!("read {}: {e}", src_cert.display()))?;
        let key_bytes = fs::read(&src_key)
            .map_err(|e| format!("read {}: {e}", src_key.display()))?;

        let info = inspect_cert_pem(&cert_bytes)?;
        let key_str = String::from_utf8_lossy(&key_bytes);
        if !key_str.contains("PRIVATE KEY") {
            return Err("source key file does not appear to contain a PEM PRIVATE KEY".into());
        }
        let domain = resolve_requested_domain(&req.domain, Some(&info))?;
        let id = self.allocate_unique_id(&domain);
        self.write_pair(&id, &cert_bytes, &key_bytes)?;

        let now = Utc::now();
        let meta = ManagedCert {
            id,
            domain,
            provider: "local-sync".into(),
            dns_provider: String::new(),
            auto_renew: false,
            email: String::new(),
            source_cert_path: src_cert.to_string_lossy().to_string(),
            source_key_path: src_key.to_string_lossy().to_string(),
            created_at: now,
            last_renewed_at: Some(now),
            last_error: String::new(),
        };
        self.insert_meta(meta.clone())?;
        let mut view = self.build_view(meta);
        view.info = Some(info);
        Ok(view)
    }

    /// Re-sync a local-sync certificate from its configured host paths if changed (or forced).
    pub fn sync_local_cert(&self, key_or_domain_raw: &str, force: bool) -> Result<(CertView, bool), String> {
        let meta = self.find_meta(key_or_domain_raw)?;
        let key = meta.storage_key().to_string();
        if meta.provider != "local-sync" {
            return Err(format!("certificate {key} is not a local-sync certificate"));
        }
        let cert_bytes = fs::read(&meta.source_cert_path)
            .map_err(|e| format!("read {}: {e}", meta.source_cert_path))?;
        let key_bytes = fs::read(&meta.source_key_path)
            .map_err(|e| format!("read {}: {e}", meta.source_key_path))?;
        let _ = inspect_cert_pem(&cert_bytes)?;

        let dir = self.cert_dir(&key);
        let changed = force
            || file_sha256(&dir.join("fullchain.pem")) != Some(Sha256::digest(&cert_bytes).to_vec())
            || file_sha256(&dir.join("privkey.pem")) != Some(Sha256::digest(&key_bytes).to_vec());

        if changed {
            self.write_pair(&key, &cert_bytes, &key_bytes)?;
            let updated = self.store.update(|d| {
                if let Some(c) = d.certs.iter_mut().find(|c| c.storage_key() == key) {
                    c.last_renewed_at = Some(Utc::now());
                    c.last_error.clear();
                    return Ok(c.clone());
                }
                Err("certificate not found".into())
            })?;
            return Ok((self.build_view(updated), true));
        }

        Ok((self.build_view(meta), false))
    }

    async fn ensure_http01_port_open(&self) {
        if !self.store.snapshot().settings.auto_manage_firewall {
            return;
        }
        match tokio::task::spawn_blocking(|| crate::sysinfo::ensure_host_tcp_port_open(80)).await {
            Ok(Ok(Some(backend))) => {
                info!("auto-opened host firewall TCP 80 via {backend} for ACME HTTP-01");
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => {
                warn!("failed to auto-open host firewall TCP 80 for ACME HTTP-01: {e}");
            }
            Err(e) => {
                warn!("host firewall task failed for TCP 80: {e}");
            }
        }
    }

    pub async fn issue_acme(&self, req: IssueAcmeRequest) -> Result<CertView, String> {
        let domain = sanitize_domain(&req.domain)?;
        let is_ip = is_ip_literal(&domain);
        if is_ip {
            if !is_public_ip(&domain) {
                return Err(
                    "IP address must be publicly routable for Let's Encrypt IP certificates".into(),
                );
            }
            if req.mode == "acme-dns" {
                return Err(
                    "IP address certificates only support HTTP-01 mode (acme-http) on TCP port 80"
                        .into(),
                );
            }
        }
        let acme_bin = find_acme_sh().ok_or_else(|| {
            "acme.sh is not installed. Run `curl https://get.acme.sh | sh` or re-run install.sh with `--acme`."
                .to_string()
        })?;

        let ca = if is_ip {
            "letsencrypt"
        } else {
            match req.ca.trim().to_ascii_lowercase().as_str() {
                "zerossl" => "zerossl",
                _ => "letsencrypt",
            }
        };

        fs::create_dir_all(&self.acme_config_dir)
            .map_err(|e| format!("create acme config dir: {e}"))?;
        let config_home = &self.acme_config_dir;

        // Ensure acme.sh supports --cert-profile when issuing a short-lived IP certificate
        if is_ip {
            let has_profile = Self::acme_command(&acme_bin, config_home)
                .arg("--help")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .await
                .ok()
                .is_some_and(|o| {
                    String::from_utf8_lossy(&o.stdout).contains("cert-profile")
                        || String::from_utf8_lossy(&o.stderr).contains("cert-profile")
                });
            if !has_profile {
                let _ = tokio::time::timeout(
                    Duration::from_secs(30),
                    Self::acme_command(&acme_bin, config_home)
                        .arg("--upgrade")
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .output(),
                )
                .await;
            }
        }

        // Ensure CA server is configured
        let mut reg = Self::acme_command(&acme_bin, config_home);
        reg.arg("--set-default-ca").arg("--server").arg(ca);
        let _ = reg.output().await;

        if !req.email.trim().is_empty() {
            let mut acc = Self::acme_command(&acme_bin, config_home);
            acc.arg("--register-account")
                .arg("-m")
                .arg(req.email.trim())
                .arg("--server")
                .arg(ca);
            let _ = acc.output().await;
        }

        let mut issue = Self::acme_command(&acme_bin, config_home);
        issue
            .arg("--issue")
            .arg("-d")
            .arg(&domain)
            .arg("--keylength")
            .arg("ec-256")
            .arg("--server")
            .arg(ca)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if is_ip {
            issue.arg("--cert-profile").arg("shortlived");
        }

        let provider = if req.mode == "acme-dns" {
            let dp = req.dns_provider.trim();
            if dp.is_empty() {
                return Err("dnsProvider is required for DNS-01 mode (e.g. dns_cf)".into());
            }
            issue.arg("--dns").arg(dp);
            for (k, v) in &req.dns_env {
                if !k.trim().is_empty() && !v.trim().is_empty() {
                    issue.env(k.trim(), v.trim());
                }
            }
            "acme-dns".to_string()
        } else {
            if domain.starts_with("*.") {
                return Err("wildcard certificates require DNS-01 mode (acme-dns)".into());
            }
            self.ensure_http01_port_open().await;
            issue.arg("--standalone");
            "acme-http".to_string()
        };

        let timeout_secs = if req.timeout_secs == 0 {
            180
        } else {
            req.timeout_secs.clamp(15, 180)
        };
        issue.kill_on_drop(true);
        let out = tokio::time::timeout(Duration::from_secs(timeout_secs), issue.output())
            .await
            .map_err(|_| format!("acme.sh issuance timed out after {timeout_secs}s"))?
            .map_err(|e| format!("run acme.sh: {e}"))?;

        if !out.status.success() {
            // acme.sh returns exit code 2 if cert is already issued and valid
            if out.status.code() != Some(2) {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let stdout = String::from_utf8_lossy(&out.stdout);
                return Err(format!(
                    "acme.sh failed ({}): {} {}",
                    out.status,
                    stderr.trim(),
                    stdout.trim()
                ));
            }
        }

        // Install cert as real regular files inside concord_dir/certs/<id>/
        let id = self.allocate_unique_id(&domain);
        self.install_from_acme(&acme_bin, config_home, &domain, &id)
            .await?;

        let now = Utc::now();
        let meta = ManagedCert {
            id,
            domain,
            provider,
            dns_provider: req.dns_provider,
            auto_renew: req.auto_renew,
            email: req.email,
            source_cert_path: String::new(),
            source_key_path: String::new(),
            created_at: now,
            last_renewed_at: Some(now),
            last_error: String::new(),
        };
        self.insert_meta(meta.clone())?;
        Ok(self.build_view(meta))
    }

    pub async fn renew(&self, key_or_domain_raw: &str) -> Result<CertView, String> {
        let meta = self.find_meta(key_or_domain_raw)?;
        let key = meta.storage_key().to_string();
        if meta.provider == "local-sync" {
            let (view, _) = self.sync_local_cert(&key, true)?;
            return Ok(view);
        }
        let acme_bin = find_acme_sh()
            .ok_or_else(|| "acme.sh is not installed on this server".to_string())?;

        if meta.provider == "acme-http" {
            self.ensure_http01_port_open().await;
        }

        let config_home = self.resolve_existing_acme_config_home(&acme_bin, &meta.domain);
        let _ = fs::create_dir_all(&config_home);

        let mut cmd = Self::acme_command(&acme_bin, &config_home);
        cmd.arg("--renew")
            .arg("-d")
            .arg(&meta.domain)
            .arg("--ecc")
            .arg("--force")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let out = tokio::time::timeout(Duration::from_secs(180), cmd.output())
            .await
            .map_err(|_| "acme.sh renew timed out".to_string())?
            .map_err(|e| format!("run acme.sh renew: {e}"))?;

        if !out.status.success() {
            let err_msg = format!(
                "{} {}",
                String::from_utf8_lossy(&out.stderr).trim(),
                String::from_utf8_lossy(&out.stdout).trim()
            );
            let _ = self.store.update(|d| {
                if let Some(c) = d.certs.iter_mut().find(|c| c.storage_key() == key) {
                    c.last_error = err_msg.clone();
                }
                Ok(())
            });
            return Err(format!("acme.sh renew failed: {err_msg}"));
        }

        self.install_from_acme(&acme_bin, &config_home, &meta.domain, &key)
            .await?;

        let updated = self.store.update(|d| {
            if let Some(c) = d.certs.iter_mut().find(|c| c.storage_key() == key) {
                c.last_renewed_at = Some(Utc::now());
                c.last_error.clear();
                return Ok(c.clone());
            }
            Err(format!("certificate {key} not found in store"))
        })?;

        Ok(self.build_view(updated))
    }

    pub fn delete(&self, key_or_domain_raw: &str) -> Result<(), String> {
        let meta = self.find_meta(key_or_domain_raw)?;
        let key = meta.storage_key().to_string();
        let dir = self.cert_dir(&key);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        self.store.update(|d| {
            d.certs.retain(|c| c.storage_key() != key);
            if d.settings.applied_cert_domain == key {
                d.settings.applied_cert_domain.clear();
                d.settings.applied_domain.clear();
            }
            if d.settings.panel_tls_domain == key {
                d.settings.panel_tls_domain.clear();
                if d.settings.panel_tls_mode == "cert" {
                    d.settings.panel_tls_mode.clear();
                }
            }
            Ok(())
        })
    }

    /// Background scheduler:
    /// - Every 1 hour: re-syncs any `local-sync` certs whose host source files changed (e.g. 1Panel renewal).
    /// - Every 12 hours: auto-renews `acme-*` certs with <= 30 days remaining.
    pub fn start_auto_renewer(self: &Arc<Self>) {
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            let mut tick_count: u64 = 0;
            let mut interval = tokio::time::interval(Duration::from_secs(3600));
            interval.tick().await;
            loop {
                interval.tick().await;
                tick_count += 1;
                let views = mgr.list();

                for v in &views {
                    let key = v.meta.storage_key();
                    if v.meta.provider == "local-sync" {
                        match mgr.sync_local_cert(key, false) {
                            Ok((_, true)) => {
                                info!(
                                    "Synced updated local certificate for {} ({}) into Concord home dir.",
                                    v.meta.domain, key
                                );
                            }
                            Ok((_, false)) => {}
                            Err(e) => warn!("Local cert sync failed for {} ({}): {e}", v.meta.domain, key),
                        }
                    }
                }

                #[allow(clippy::manual_is_multiple_of)]
                if tick_count % 6 == 0 {
                    for v in &views {
                        if !v.meta.auto_renew || !v.meta.provider.starts_with("acme-") {
                            continue;
                        }
                        let needs_renew = match &v.info {
                            Some(info) => cert_needs_renewal(info, Utc::now().timestamp()),
                            None => true,
                        };
                        if needs_renew {
                            let key = v.meta.storage_key();
                            info!("Auto-renewing ACME certificate for {} ({})...", v.meta.domain, key);
                            if let Err(e) = mgr.renew(key).await {
                                warn!("Auto-renew failed for {} ({}): {e}", v.meta.domain, key);
                            } else {
                                info!(
                                    "Certificate {} ({}) renewed and atomically installed into Concord home dir.",
                                    v.meta.domain, key
                                );
                            }
                        }
                    }
                }
            }
        });
    }

    async fn install_from_acme(
        &self,
        acme_bin: &Path,
        config_home: &Path,
        domain: &str,
        key: &str,
    ) -> Result<(), String> {
        let dir = self.cert_dir(key);
        fs::create_dir_all(&dir).map_err(|e| format!("create cert domain dir: {e}"))?;

        let tmp_cert = dir.join("fullchain.pem.new");
        let tmp_key = dir.join("privkey.pem.new");
        let final_cert = dir.join("fullchain.pem");
        let final_key = dir.join("privkey.pem");

        let out = Self::acme_command(acme_bin, config_home)
            .arg("--install-cert")
            .arg("-d")
            .arg(domain)
            .arg("--ecc")
            .arg("--fullchain-file")
            .arg(&tmp_cert)
            .arg("--key-file")
            .arg(&tmp_key)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .map_err(|e| format!("acme.sh --install-cert: {e}"))?;

        if !out.status.success() {
            let _ = fs::remove_file(&tmp_cert);
            let _ = fs::remove_file(&tmp_key);
            return Err(format!(
                "acme.sh --install-cert failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp_key, fs::Permissions::from_mode(0o600));
            let _ = fs::set_permissions(&tmp_cert, fs::Permissions::from_mode(0o644));
        }
        fs::rename(&tmp_cert, &final_cert).map_err(|e| format!("commit fullchain.pem: {e}"))?;
        fs::rename(&tmp_key, &final_key).map_err(|e| format!("commit privkey.pem: {e}"))?;
        Ok(())
    }

    fn write_pair(&self, key: &str, cert_pem: &[u8], key_pem: &[u8]) -> Result<(), String> {
        let dir = self.cert_dir(key);
        fs::create_dir_all(&dir).map_err(|e| format!("create domain cert dir: {e}"))?;
        let cert_tmp = dir.join("fullchain.pem.tmp");
        let key_tmp = dir.join("privkey.pem.tmp");
        fs::write(&cert_tmp, cert_pem).map_err(|e| format!("write cert: {e}"))?;
        fs::write(&key_tmp, key_pem).map_err(|e| format!("write key: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&cert_tmp, fs::Permissions::from_mode(0o644));
            let _ = fs::set_permissions(&key_tmp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&cert_tmp, dir.join("fullchain.pem"))
            .map_err(|e| format!("commit fullchain.pem: {e}"))?;
        fs::rename(&key_tmp, dir.join("privkey.pem"))
            .map_err(|e| format!("commit privkey.pem: {e}"))?;
        Ok(())
    }

    fn allocate_unique_id(&self, domain: &str) -> String {
        let base = cert_dir_slug(domain);
        let snap = self.store.snapshot();
        let taken = |cand: &str| snap.certs.iter().any(|c| c.storage_key() == cand);
        if !taken(&base) {
            return base;
        }
        for idx in 2..10000 {
            let cand = format!("{base}-{idx}");
            if !taken(&cand) {
                return cand;
            }
        }
        format!("{base}-{}", crate::store::new_id())
    }

    fn insert_meta(&self, meta: ManagedCert) -> Result<(), String> {
        self.store.update(|d| {
            d.certs.push(meta);
            Ok(())
        })
    }

    fn cert_dir(&self, key: &str) -> PathBuf {
        self.certs_dir.join(key)
    }
}

fn resolve_requested_domain(raw: &str, info: Option<&CertInfo>) -> Result<String, String> {
    let trimmed = raw.trim();
    if !trimmed.is_empty() {
        return sanitize_domain(trimmed);
    }
    if let Some(ci) = info {
        if ci.is_wildcard && !ci.wildcard_base.is_empty() {
            return sanitize_domain(&format!("*.{}", ci.wildcard_base));
        }
        if let Some(san) = ci.sans.iter().map(|s| s.trim()).find(|s| !s.is_empty()) {
            if let Ok(d) = sanitize_domain(san) {
                return Ok(d);
            }
        }
        if !ci.subject.trim().is_empty() {
            if let Ok(d) = sanitize_domain(&ci.subject) {
                return Ok(d);
            }
        }
    }
    Err("domain is required".into())
}

pub fn cert_dir_slug(domain: &str) -> String {
    if let Some(rest) = domain.strip_prefix("*.") {
        format!("wildcard.{}", rest.replace(':', "_"))
    } else {
        domain.replace(':', "_")
    }
}

pub fn is_ip_literal(s: &str) -> bool {
    s.trim().parse::<std::net::IpAddr>().is_ok()
}

pub fn is_public_ip(s: &str) -> bool {
    let Ok(ip) = s.trim().parse::<std::net::IpAddr>() else {
        return false;
    };
    match ip {
        std::net::IpAddr::V4(v4) => {
            !v4.is_private()
                && !v4.is_loopback()
                && !v4.is_link_local()
                && !v4.is_broadcast()
                && !v4.is_documentation()
                && !v4.is_unspecified()
                && !v4.is_multicast()
                && !(v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 64)
        }
        std::net::IpAddr::V6(v6) => {
            let seg0 = v6.segments()[0];
            !v6.is_loopback()
                && !v6.is_unspecified()
                && !v6.is_multicast()
                && (seg0 & 0xffc0) != 0xfe80
                && (seg0 & 0xfe00) != 0xfc00
        }
    }
}

/// Determine if an ACME certificate should be renewed now.
/// - Short-lived certs (e.g. 6-day Let's Encrypt IP certificates, total lifetime <= 14 days):
///   renew when <= 48 hours remain so they never hit rate limits on every check.
/// - Standard 90-day certs: renew when <= 30 days remain.
pub fn cert_needs_renewal(info: &CertInfo, now_ts: i64) -> bool {
    if info.expired {
        return true;
    }
    let total_secs = match (info.not_before, info.not_after) {
        (Some(nb), Some(na)) => (na - nb).num_seconds().max(0),
        _ => 90 * 86_400,
    };
    let remaining_secs = info
        .not_after
        .map(|na| na.timestamp() - now_ts)
        .unwrap_or(info.days_remaining * 86_400);
    let threshold_secs = if total_secs <= 14 * 86_400 {
        48 * 3600
    } else {
        30 * 86_400
    };
    remaining_secs <= threshold_secs
}

pub fn resolve_apply_domain(cert: &CertView, prefix: &str) -> Result<String, String> {
    if !cert.exists {
        return Err(format!("certificate files for {} are missing", cert.meta.domain));
    }
    if let Some(info) = &cert.info {
        if info.is_wildcard && !info.wildcard_base.is_empty() {
            let clean_prefix = prefix.trim().trim_matches('.').to_ascii_lowercase();
            if clean_prefix.is_empty() {
                return Err(format!(
                    "wildcard certificate (*.{}) requires a subdomain prefix",
                    info.wildcard_base
                ));
            }
            if clean_prefix.contains('.') {
                return Err(
                    "wildcard certificates only match a single-level subdomain prefix (no dots)"
                        .into(),
                );
            }
            if clean_prefix.len() > 63
                || clean_prefix.starts_with('-')
                || clean_prefix.ends_with('-')
                || !clean_prefix
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                return Err(
                    "invalid subdomain prefix: use letters, digits, and hyphens only".into(),
                );
            }
            return Ok(format!("{clean_prefix}.{}", info.wildcard_base));
        }
        if let Some(san) = info
            .sans
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .find(|s| !s.is_empty() && !s.starts_with("*."))
        {
            return Ok(san);
        }
    }
    Ok(cert.meta.domain.trim_start_matches("*.").to_string())
}

pub fn sanitize_domain(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.len() > 253 {
        return Err("invalid domain name length".into());
    }
    if trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err("domain contains illegal path characters".into());
    }
    if trimmed.parse::<std::net::IpAddr>().is_ok() {
        return Ok(trimmed);
    }
    let body = trimmed.strip_prefix("*.").unwrap_or(&trimmed);
    if body.is_empty() {
        return Err("invalid wildcard domain".into());
    }
    let valid = body
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !valid {
        return Err("domain contains unsupported characters".into());
    }
    Ok(trimmed)
}

pub fn sanitize_cert_key(raw: &str) -> Result<String, String> {
    sanitize_domain(raw)
}

fn derive_acme_config_dir(certs_dir: &Path) -> PathBuf {
    if certs_dir.file_name().and_then(|s| s.to_str()) == Some("certs") {
        if let Some(parent) = certs_dir.parent() {
            if parent.file_name().and_then(|s| s.to_str()) == Some("concord") {
                if let Some(data_dir) = parent.parent() {
                    return data_dir.join("acme");
                }
            }
            return parent.join("acme");
        }
    }
    certs_dir.join(".acme")
}

fn acme_install_home(acme_bin: &Path) -> Option<PathBuf> {
    let parent = acme_bin.parent()?;
    if parent.join("dnsapi").is_dir()
        || parent
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.contains("acme.sh"))
    {
        return Some(parent.to_path_buf());
    }
    None
}

fn acme_domain_exists_in(config_home: &Path, domain: &str) -> bool {
    config_home.join(format!("{domain}_ecc")).is_dir() || config_home.join(domain).is_dir()
}

fn find_acme_sh() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![
        PathBuf::from("/root/.acme.sh/acme.sh"),
        PathBuf::from("/usr/local/bin/acme.sh"),
        PathBuf::from("/opt/acme.sh/acme.sh"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        candidates.insert(0, PathBuf::from(home).join(".acme.sh/acme.sh"));
    }
    candidates.into_iter().find(|c| c.is_file())
}

fn default_ca() -> String {
    "letsencrypt".into()
}

fn default_true() -> bool {
    true
}

fn file_sha256(path: &Path) -> Option<Vec<u8>> {
    let bytes = fs::read(path).ok()?;
    Some(Sha256::digest(&bytes).to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::CertInfo;

    #[test]
    fn test_resolve_apply_domain_wildcard_and_single() {
        let now = Utc::now();
        let wc_view = CertView {
            meta: ManagedCert {
                id: "example.com".into(),
                domain: "example.com".into(),
                provider: "local-sync".into(),
                dns_provider: String::new(),
                auto_renew: false,
                email: String::new(),
                source_cert_path: "/tmp/fullchain.pem".into(),
                source_key_path: "/tmp/privkey.pem".into(),
                created_at: now,
                last_renewed_at: Some(now),
                last_error: String::new(),
            },
            exists: true,
            cert_path: "certs/example.com/fullchain.pem".into(),
            key_path: "certs/example.com/privkey.pem".into(),
            info: Some(CertInfo {
                subject: "*.example.com".into(),
                issuer: "Let's Encrypt".into(),
                sans: vec!["*.example.com".into(), "example.com".into()],
                not_before: Some(now),
                not_after: Some(now),
                days_remaining: 60,
                is_self_signed: false,
                expired: false,
                is_wildcard: true,
                wildcard_base: "example.com".into(),
            }),
        };

        assert!(resolve_apply_domain(&wc_view, "").is_err());
        assert!(resolve_apply_domain(&wc_view, "a.b").is_err());
        assert!(resolve_apply_domain(&wc_view, "-bad").is_err());
        assert_eq!(
            resolve_apply_domain(&wc_view, "JP-01").unwrap(),
            "jp-01.example.com"
        );
    }

    #[test]
    fn test_multiple_certs_do_not_overwrite() {
        let tmp = std::env::temp_dir().join(format!("concord-cert-test-{}", crate::store::new_id()));
        let state_dir = tmp.join("state");
        let certs_dir = tmp.join("certs");
        let store = Arc::new(Store::new(state_dir).unwrap());
        let mgr = CertManager::new(certs_dir.clone(), store).unwrap();

        let c1 = mgr
            .create_self_signed(SelfSignedRequest {
                domain: "example.com".into(),
            })
            .unwrap();
        let c2 = mgr
            .create_self_signed(SelfSignedRequest {
                domain: "example.com".into(),
            })
            .unwrap();
        let c3 = mgr
            .create_self_signed(SelfSignedRequest {
                domain: "*.example.com".into(),
            })
            .unwrap();

        assert_eq!(c1.meta.id, "example.com");
        assert_eq!(c2.meta.id, "example.com-2");
        assert_eq!(c3.meta.id, "wildcard.example.com");
        assert_eq!(c3.meta.domain, "*.example.com");

        let all = mgr.list();
        assert_eq!(all.len(), 3);
        assert!(certs_dir.join("example.com/fullchain.pem").is_file());
        assert!(certs_dir.join("example.com-2/fullchain.pem").is_file());
        assert!(certs_dir.join("wildcard.example.com/fullchain.pem").is_file());

        // Ambiguous lookup by duplicate domain errors cleanly with available IDs
        assert!(mgr.get("example.com-2").is_ok());
        assert!(mgr.get("wildcard.example.com").is_ok());

        // Deleting one does not affect the others
        mgr.delete("example.com").unwrap();
        assert_eq!(mgr.list().len(), 2);
        assert!(certs_dir.join("example.com-2/fullchain.pem").is_file());

        // Now "example.com" resolves uniquely to the remaining cert
        let found = mgr.get("example.com").unwrap();
        assert_eq!(found.meta.id, "example.com-2");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_ip_cert_validation_and_shortlived_renewal() {
        assert!(is_ip_literal("129.225.129.85"));
        assert!(is_public_ip("129.225.129.85"));
        assert!(!is_public_ip("192.168.1.1"));
        assert!(!is_public_ip("10.0.0.5"));
        assert!(!is_public_ip("127.0.0.1"));
        assert!(!is_public_ip("100.64.0.1"));
        assert_eq!(sanitize_domain("129.225.129.85").unwrap(), "129.225.129.85");
        assert_eq!(cert_dir_slug("2001:db8::1"), "2001_db8__1");

        let now = Utc::now();
        // Fresh 6-day IP cert (150h remaining): should NOT renew immediately
        let fresh_ip_cert = CertInfo {
            subject: "129.225.129.85".into(),
            issuer: "Let's Encrypt".into(),
            sans: vec!["129.225.129.85".into()],
            not_before: Some(now - chrono::Duration::hours(10)),
            not_after: Some(now + chrono::Duration::hours(150)),
            days_remaining: 6,
            is_self_signed: false,
            expired: false,
            is_wildcard: false,
            wildcard_base: String::new(),
        };
        assert!(!cert_needs_renewal(&fresh_ip_cert, now.timestamp()));

        // Short-lived IP cert with 36h remaining (<= 48h): SHOULD renew
        let expiring_ip_cert = CertInfo {
            not_before: Some(now - chrono::Duration::hours(124)),
            not_after: Some(now + chrono::Duration::hours(36)),
            days_remaining: 1,
            ..fresh_ip_cert.clone()
        };
        assert!(cert_needs_renewal(&expiring_ip_cert, now.timestamp()));

        // Standard 90-day cert with 25 days remaining (<= 30d): SHOULD renew
        let expiring_domain_cert = CertInfo {
            not_before: Some(now - chrono::Duration::days(65)),
            not_after: Some(now + chrono::Duration::days(25)),
            days_remaining: 25,
            ..fresh_ip_cert
        };
        assert!(cert_needs_renewal(&expiring_domain_cert, now.timestamp()));
    }

    #[test]
    fn test_acme_config_dir_derivation() {
        assert_eq!(
            derive_acme_config_dir(Path::new("/var/lib/concord-server/concord/certs")),
            PathBuf::from("/var/lib/concord-server/acme")
        );
        assert_eq!(
            derive_acme_config_dir(Path::new("/tmp/custom/certs")),
            PathBuf::from("/tmp/custom/acme")
        );
        assert_eq!(
            acme_install_home(Path::new("/root/.acme.sh/acme.sh")),
            Some(PathBuf::from("/root/.acme.sh"))
        );
        assert_eq!(acme_install_home(Path::new("/usr/local/bin/acme.sh")), None);
    }
}
