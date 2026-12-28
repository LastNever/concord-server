use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tar::Archive;
use tokio::process::Command;
use tracing::{info, warn};

use crate::config::AppConfig;
use crate::core::CoreManager;
use crate::store::Store;

const UPSTREAM_REPO: &str = "concord-net/concord";
const PANEL_REPO: &str = "LastNever/concord-server";
static UPGRADE_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static PANEL_UPGRADE_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
pub struct CoreUpdateInfo {
    #[serde(rename = "currentVersion")]
    pub current_version: String,
    #[serde(rename = "latestVersion")]
    pub latest_version: String,
    #[serde(rename = "updateAvailable")]
    pub update_available: bool,
    #[serde(rename = "publishedAt")]
    pub published_at: String,
    #[serde(rename = "releaseUrl")]
    pub release_url: String,
    #[serde(rename = "releaseNotes")]
    pub release_notes: String,
    #[serde(rename = "assetName")]
    pub asset_name: String,
    #[serde(rename = "assetSize")]
    pub asset_size: u64,
    #[serde(rename = "corePath")]
    pub core_path: String,
    pub persisted: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CoreUpgradeRequest {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub proxy: String,
    #[serde(default)]
    pub mirror: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CoreUpgradeResult {
    pub ok: bool,
    #[serde(rename = "previousVersion")]
    pub previous_version: String,
    #[serde(rename = "newVersion")]
    pub new_version: String,
    #[serde(rename = "assetName")]
    pub asset_name: String,
    pub sha256: String,
    #[serde(rename = "corePath")]
    pub core_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PanelUpdateInfo {
    #[serde(rename = "currentVersion")]
    pub current_version: String,
    #[serde(rename = "latestVersion")]
    pub latest_version: String,
    #[serde(rename = "updateAvailable")]
    pub update_available: bool,
    #[serde(rename = "publishedAt")]
    pub published_at: String,
    #[serde(rename = "releaseUrl")]
    pub release_url: String,
    #[serde(rename = "releaseNotes")]
    pub release_notes: String,
    #[serde(rename = "assetName")]
    pub asset_name: String,
    #[serde(rename = "assetSize")]
    pub asset_size: u64,
    #[serde(rename = "canSelfUpgrade")]
    pub can_self_upgrade: bool,
}

/// Start background scheduler that checks for upstream Concord core updates
/// (`settings.auto_update_core`) and panel self-updates (`settings.auto_update_panel`, default true).
pub fn start_core_auto_updater(core: Arc<CoreManager>, cfg: AppConfig, store: Arc<Store>) {
    tokio::spawn(async move {
        let mut elapsed_hours: u32 = 0;
        let mut interval = tokio::time::interval(Duration::from_secs(3600));
        interval.tick().await;
        loop {
            interval.tick().await;
            elapsed_hours = elapsed_hours.saturating_add(1);
            let settings = store.snapshot().settings;
            if !settings.auto_update_core && !settings.auto_update_panel {
                elapsed_hours = 0;
                continue;
            }
            let target_hours = settings.auto_update_interval_hours.clamp(1, 720);
            if elapsed_hours < target_hours {
                continue;
            }
            elapsed_hours = 0;

            if settings.auto_update_core {
                let cur_ver = core.status().concord_version;
                match check_upstream_update(
                    &cfg,
                    &cur_ver,
                    &settings.update_proxy,
                    &settings.update_mirror,
                )
                .await
                {
                    Ok(info) if info.update_available => {
                        info!(
                            "Auto-update detected newer Concord core {} -> {}; upgrading...",
                            info.current_version, info.latest_version
                        );
                        let req = CoreUpgradeRequest {
                            version: info.latest_version,
                            proxy: settings.update_proxy.clone(),
                            mirror: settings.update_mirror.clone(),
                        };
                        match upgrade_core(&core, &cfg, req).await {
                            Ok(res) => info!("Auto-upgraded Concord core to {}", res.new_version),
                            Err(e) => warn!("Auto-upgrade of Concord core failed: {e}"),
                        }
                    }
                    Ok(_) => {}
                    Err(e) => warn!("Scheduled Concord core update check failed: {e}"),
                }
            }

            if settings.auto_update_panel && can_self_upgrade_panel() {
                match check_panel_update(&cfg, &settings.update_proxy, &settings.update_mirror)
                    .await
                {
                    Ok(info)
                        if info.update_available
                            && is_newer_semver(&info.current_version, &info.latest_version) =>
                    {
                        info!(
                            "Auto-update detected newer panel {} -> {}; upgrading and restarting...",
                            info.current_version, info.latest_version
                        );
                        let req = CoreUpgradeRequest {
                            version: info.latest_version,
                            proxy: settings.update_proxy.clone(),
                            mirror: settings.update_mirror.clone(),
                        };
                        match upgrade_panel(&cfg, req).await {
                            Ok(res) => info!(
                                "Auto-upgraded concord-server panel to {}; restart scheduled.",
                                res.new_version
                            ),
                            Err(e) => warn!("Auto-upgrade of concord-server panel failed: {e}"),
                        }
                    }
                    Ok(_) => {}
                    Err(e) => warn!("Scheduled panel update check failed: {e}"),
                }
            }
        }
    });
}

pub async fn check_panel_update(
    cfg: &AppConfig,
    proxy: &str,
    mirror: &str,
) -> Result<PanelUpdateInfo, String> {
    let client = build_http_client(proxy, Duration::from_secs(20))?;
    let rel = fetch_release_from(&client, PANEL_REPO, "latest").await?;
    let asset_name = panel_asset_name()?;
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .ok_or_else(|| format!("release {} missing asset {asset_name}", rel.tag_name))?;
    let _ = mirror;
    Ok(PanelUpdateInfo {
        current_version: cfg.version.clone(),
        latest_version: rel.tag_name.clone(),
        update_available: is_newer_semver(&cfg.version, &rel.tag_name),
        published_at: rel.published_at,
        release_url: rel.html_url,
        release_notes: rel.body.chars().take(4000).collect(),
        asset_name: asset.name.clone(),
        asset_size: asset.size,
        can_self_upgrade: can_self_upgrade_panel(),
    })
}

pub async fn upgrade_panel(
    cfg: &AppConfig,
    req: CoreUpgradeRequest,
) -> Result<CoreUpgradeResult, String> {
    if !can_self_upgrade_panel() {
        return Err(
            "Self-upgrade is only supported on native Linux systemd installs; in Docker, pull the latest image instead."
                .into(),
        );
    }
    if PANEL_UPGRADE_IN_PROGRESS
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("panel upgrade is already in progress".into());
    }
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            PANEL_UPGRADE_IN_PROGRESS.store(false, Ordering::SeqCst);
        }
    }
    let _guard = Guard;

    let client = build_http_client(&req.proxy, Duration::from_secs(180))?;
    let tag = if req.version.trim().is_empty() {
        "latest"
    } else {
        req.version.trim()
    };
    let rel = fetch_release_from(&client, PANEL_REPO, tag).await?;
    let asset_name = panel_asset_name()?;
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .ok_or_else(|| format!("release {} missing asset {asset_name}", rel.tag_name))?;
    let sums_asset = rel
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS")
        .ok_or_else(|| format!("SHA256SUMS missing in release {}", rel.tag_name))?;

    let asset_url = apply_mirror(&asset.browser_download_url, &req.mirror);
    let sums_url = apply_mirror(&sums_asset.browser_download_url, &req.mirror);

    let archive_bytes = download_bytes(&client, &asset_url).await?;
    let sums_text = String::from_utf8(download_bytes(&client, &sums_url).await?)
        .map_err(|e| format!("invalid UTF-8 in SHA256SUMS: {e}"))?;
    let expected = find_expected_sha256(&sums_text, &asset.name)
        .ok_or_else(|| format!("SHA256SUMS does not list {}", asset.name))?;
    let actual = hex::encode(Sha256::digest(&archive_bytes));
    if !actual.eq_ignore_ascii_case(&expected) {
        return Err(format!(
            "SHA256 verification failed for {} (expected {}, got {})",
            asset.name, expected, actual
        ));
    }

    let current_exe =
        std::env::current_exe().map_err(|e| format!("resolve current executable: {e}"))?;
    let staging = current_exe.with_extension("new");
    extract_named_from_targz(&archive_bytes, "concord-serverd", &staging)?;
    set_executable(&staging);

    let backup = current_exe.with_extension("bak");
    let _ = fs::remove_file(&backup);
    fs::rename(&current_exe, &backup).map_err(|e| format!("backup panel binary: {e}"))?;
    if let Err(e) = fs::rename(&staging, &current_exe) {
        let _ = fs::rename(&backup, &current_exe);
        return Err(format!("replace panel binary: {e}"));
    }

    // Trigger systemd restart shortly after HTTP response is sent
    tokio::spawn(async {
        tokio::time::sleep(Duration::from_millis(800)).await;
        let _ = Command::new("systemctl")
            .args(["restart", "concord-server"])
            .status()
            .await;
    });

    Ok(CoreUpgradeResult {
        ok: true,
        previous_version: cfg.version.clone(),
        new_version: rel.tag_name,
        asset_name: asset.name.clone(),
        sha256: actual,
        core_path: current_exe.to_string_lossy().to_string(),
    })
}

fn can_self_upgrade_panel() -> bool {
    cfg!(target_os = "linux")
        && !Path::new("/.dockerenv").exists()
        && Path::new("/run/systemd/system").is_dir()
}

fn panel_asset_name() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Ok("concord-server-linux-amd64.tar.gz"),
        ("linux", "aarch64") => Ok("concord-server-linux-arm64.tar.gz"),
        (os, arch) => Err(format!("unsupported platform for panel upgrade: {os}/{arch}")),
    }
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Seed the persistent `<data_dir>/bin/concord-core` from the bundled seed directory on first boot.
/// Existing persisted binaries are never overwritten, so in-panel core upgrades survive Docker image
/// recreations and panel upgrades.
pub fn ensure_persisted_core(cfg: &AppConfig) {
    if cfg.concord_bin_override.is_some() {
        return;
    }
    if let Err(e) = fs::create_dir_all(&cfg.bin_dir) {
        warn!("failed to create persisted bin dir {}: {e}", cfg.bin_dir.display());
        return;
    }
    let dst_bin = cfg.persisted_core_path();
    let dst_ver = cfg.persisted_version_path();
    if dst_bin.is_file() {
        return;
    }

    let Some(seed_dir) = &cfg.seed_dir else {
        return;
    };
    let src_bin = seed_dir.join("concord-core");
    if !src_bin.is_file() {
        return;
    }
    match fs::copy(&src_bin, &dst_bin) {
        Ok(_) => {
            set_executable(&dst_bin);
            let src_ver = seed_dir.join("concord-version");
            if src_ver.is_file() {
                let _ = fs::copy(&src_ver, &dst_ver);
            }
            info!(
                "Seeded persisted Concord core into {}",
                dst_bin.display()
            );
        }
        Err(e) => warn!("failed to seed persisted Concord core: {e}"),
    }
}

/// Build a tokio `Command` that launches `binary_path` using the self-contained musl dynamic loader
/// when present on Linux (enabling musl + jemalloc low-RSS on any glibc distro).
pub fn build_concord_command(cfg: &AppConfig, binary_path: &Path) -> Command {
    if cfg.concord_bin_override.is_none() {
        if let Some(musl_dir) = &cfg.musl_dir {
            let ld_name = if cfg!(target_arch = "aarch64") {
                "ld-musl-aarch64.so.1"
            } else {
                "ld-musl-x86_64.so.1"
            };
            let ld_path = musl_dir.join(ld_name);
            if ld_path.is_file() {
                let mut cmd = Command::new(&ld_path);
                cmd.arg("--library-path").arg(musl_dir).arg(binary_path);
                apply_low_rss_env(&mut cmd);
                return cmd;
            }
        }
    }
    let mut cmd = Command::new(binary_path);
    apply_low_rss_env(&mut cmd);
    cmd
}

/// Synchronous version for quick `--version` probing.
pub fn probe_binary_version(cfg: &AppConfig, binary_path: &Path) -> Option<String> {
    let mut cmd = if cfg.concord_bin_override.is_none() {
        if let Some(musl_dir) = &cfg.musl_dir {
            let ld_name = if cfg!(target_arch = "aarch64") {
                "ld-musl-aarch64.so.1"
            } else {
                "ld-musl-x86_64.so.1"
            };
            let ld_path = musl_dir.join(ld_name);
            if ld_path.is_file() {
                let mut c = std::process::Command::new(&ld_path);
                c.arg("--library-path").arg(musl_dir).arg(binary_path);
                c
            } else {
                std::process::Command::new(binary_path)
            }
        } else {
            std::process::Command::new(binary_path)
        }
    } else {
        std::process::Command::new(binary_path)
    };
    let out = cmd.arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!txt.is_empty()).then_some(txt)
}

fn apply_low_rss_env(cmd: &mut Command) {
    if std::env::var("_RJEM_MALLOC_CONF").is_err() {
        cmd.env(
            "_RJEM_MALLOC_CONF",
            "narenas:1,dirty_decay_ms:0,muzzy_decay_ms:0,tcache:false",
        );
    }
}

pub async fn check_upstream_update(
    cfg: &AppConfig,
    current_version: &str,
    proxy: &str,
    mirror: &str,
) -> Result<CoreUpdateInfo, String> {
    let client = build_http_client(proxy, Duration::from_secs(20))?;
    let rel = fetch_release(&client, "latest").await?;
    let suffix = target_asset_suffix()?;
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name.ends_with(suffix))
        .ok_or_else(|| format!("no release asset matching *{suffix} in {}", rel.tag_name))?;

    let _ = mirror; // accepted for symmetry with upgrade call
    let active_bin = cfg.active_core_binary();
    let persisted = cfg.concord_bin_override.is_none() && cfg.persisted_core_path().is_file();

    Ok(CoreUpdateInfo {
        current_version: current_version.to_string(),
        latest_version: rel.tag_name.clone(),
        update_available: !versions_match(current_version, &rel.tag_name),
        published_at: rel.published_at,
        release_url: rel.html_url,
        release_notes: rel.body.chars().take(4000).collect(),
        asset_name: asset.name.clone(),
        asset_size: asset.size,
        core_path: active_bin.to_string_lossy().to_string(),
        persisted,
    })
}

pub async fn upgrade_core(
    core: &Arc<CoreManager>,
    cfg: &AppConfig,
    req: CoreUpgradeRequest,
) -> Result<CoreUpgradeResult, String> {
    if cfg.concord_bin_override.is_some() {
        return Err(
            "CONCORD_BIN override is set; unset CONCORD_BIN to use the persisted upgradable core in <data_dir>/bin."
                .into(),
        );
    }
    if UPGRADE_IN_PROGRESS
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("another Concord core upgrade is already in progress".into());
    }
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            UPGRADE_IN_PROGRESS.store(false, Ordering::SeqCst);
        }
    }
    let _guard = Guard;

    let previous_version = core.status().concord_version;
    let client = build_http_client(&req.proxy, Duration::from_secs(180))?;
    let requested_tag = if req.version.trim().is_empty() {
        "latest"
    } else {
        req.version.trim()
    };
    let rel = fetch_release(&client, requested_tag).await?;
    let suffix = target_asset_suffix()?;

    let asset = rel
        .assets
        .iter()
        .find(|a| a.name.ends_with(suffix))
        .ok_or_else(|| format!("no asset matching *{suffix} in release {}", rel.tag_name))?;
    let sums_asset = rel
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS")
        .ok_or_else(|| format!("SHA256SUMS missing in release {}", rel.tag_name))?;

    let asset_url = apply_mirror(&asset.browser_download_url, &req.mirror);
    let sums_url = apply_mirror(&sums_asset.browser_download_url, &req.mirror);

    info!(
        "Downloading Concord core {} ({})...",
        rel.tag_name, asset.name
    );
    let archive_bytes = download_bytes(&client, &asset_url).await?;
    let sums_text = String::from_utf8(download_bytes(&client, &sums_url).await?)
        .map_err(|e| format!("invalid UTF-8 in SHA256SUMS: {e}"))?;

    let expected_hash = find_expected_sha256(&sums_text, &asset.name)
        .ok_or_else(|| format!("SHA256SUMS does not list {}", asset.name))?;
    let actual_hash = hex::encode(Sha256::digest(&archive_bytes));
    if !actual_hash.eq_ignore_ascii_case(&expected_hash) {
        return Err(format!(
            "SHA256 verification failed for {} (expected {}, got {})",
            asset.name, expected_hash, actual_hash
        ));
    }
    info!("SHA256 verified for {} ({actual_hash})", asset.name);

    // Extract into staging dir inside <data_dir>/bin/.staging
    fs::create_dir_all(&cfg.bin_dir).map_err(|e| format!("create bin dir: {e}"))?;
    let staging_dir = cfg.bin_dir.join(".staging");
    let _ = fs::remove_dir_all(&staging_dir);
    fs::create_dir_all(&staging_dir).map_err(|e| format!("create staging dir: {e}"))?;
    let staged_bin = staging_dir.join(if cfg!(windows) {
        "concord-core.exe"
    } else {
        "concord-core"
    });

    extract_concord_from_targz(&archive_bytes, &staged_bin)?;
    set_executable(&staged_bin);

    // Preflight test new binary against current synthesized server config BEFORE stopping active core
    let yaml = core.active_config_yaml();
    let preflight_cfg = staging_dir.join("preflight.yaml");
    fs::write(&preflight_cfg, yaml.as_bytes())
        .map_err(|e| format!("write preflight config: {e}"))?;

    let check_out = tokio::time::timeout(
        Duration::from_secs(20),
        build_concord_command(cfg, &staged_bin)
            .arg("-t")
            .arg("-c")
            .arg(&preflight_cfg)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output(),
    )
    .await
    .map_err(|_| "new Concord binary preflight (-t) timed out".to_string())?
    .map_err(|e| format!("failed to execute new Concord binary: {e}"))?;

    if !check_out.status.success() {
        let msg = format!(
            "{} {}",
            String::from_utf8_lossy(&check_out.stdout).trim(),
            String::from_utf8_lossy(&check_out.stderr).trim()
        );
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(format!(
            "new Concord {} rejected current config during preflight (-t); upgrade aborted with zero downtime: {}",
            rel.tag_name,
            msg.trim()
        ));
    }

    // Atomic swap with rollback backup
    let dst_bin = cfg.persisted_core_path();
    let backup_bin = cfg.bin_dir.join("concord-core.bak");
    let ver_file = cfg.persisted_version_path();
    let old_ver_content = fs::read_to_string(&ver_file).ok();

    core.stop().await;

    let had_existing = dst_bin.is_file();
    if had_existing {
        let _ = fs::remove_file(&backup_bin);
        fs::rename(&dst_bin, &backup_bin)
            .map_err(|e| format!("backup existing core binary: {e}"))?;
    }

    if let Err(e) = fs::rename(&staged_bin, &dst_bin) {
        if had_existing {
            let _ = fs::rename(&backup_bin, &dst_bin);
        }
        let _ = fs::remove_dir_all(&staging_dir);
        let _ = core.start().await;
        return Err(format!("install new core binary: {e}"));
    }

    let _ = fs::write(&ver_file, format!("{}\n", rel.tag_name));
    let _ = fs::remove_dir_all(&staging_dir);

    core.refresh_version(&rel.tag_name);
    let (_, start_res) = core.start().await;
    if let Err(start_err) = start_res {
        warn!("New Concord {} failed to start ({start_err}); rolling back!", rel.tag_name);
        core.stop().await;
        if had_existing && backup_bin.is_file() {
            let _ = fs::remove_file(&dst_bin);
            let _ = fs::rename(&backup_bin, &dst_bin);
            if let Some(old_v) = old_ver_content {
                let _ = fs::write(&ver_file, old_v);
            }
            core.refresh_version(&previous_version);
            let _ = core.start().await;
        }
        return Err(format!(
            "new Concord {} failed to start ({start_err}); rolled back to {}",
            rel.tag_name, previous_version
        ));
    }

    let _ = fs::remove_file(&backup_bin);
    let final_ver = core.status().concord_version;
    info!(
        "Upgraded Concord core in {} from {} to {}",
        dst_bin.display(),
        previous_version,
        final_ver
    );

    Ok(CoreUpgradeResult {
        ok: true,
        previous_version,
        new_version: final_ver,
        asset_name: asset.name.clone(),
        sha256: actual_hash,
        core_path: dst_bin.to_string_lossy().to_string(),
    })
}

fn target_asset_suffix() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Ok("-x86_64-unknown-linux-musl.tar.gz"),
        ("linux", "aarch64") => Ok("-aarch64-unknown-linux-musl.tar.gz"),
        (os, arch) => Err(format!(
            "in-panel core upgrade is only supported on Linux amd64/arm64 (current: {os}/{arch})"
        )),
    }
}

fn build_http_client(proxy: &str, timeout: Duration) -> Result<reqwest::Client, String> {
    let mut b = reqwest::Client::builder()
        .timeout(timeout)
        .user_agent("concord-server");
    if !proxy.trim().is_empty() {
        let p = reqwest::Proxy::all(proxy.trim()).map_err(|e| format!("invalid proxy URL: {e}"))?;
        b = b.proxy(p);
    }
    b.build().map_err(|e| format!("build http client: {e}"))
}

async fn fetch_release(client: &reqwest::Client, tag: &str) -> Result<GhRelease, String> {
    fetch_release_from(client, UPSTREAM_REPO, tag).await
}

async fn fetch_release_from(
    client: &reqwest::Client,
    repo: &str,
    tag: &str,
) -> Result<GhRelease, String> {
    let url = if tag == "latest" {
        format!("https://api.github.com/repos/{repo}/releases/latest")
    } else {
        let encoded = tag.replace('+', "%2B");
        format!("https://api.github.com/repos/{repo}/releases/tags/{encoded}")
    };
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("query GitHub release ({url}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub API returned {} for {url}", resp.status()));
    }
    resp.json::<GhRelease>()
        .await
        .map_err(|e| format!("parse GitHub release JSON: {e}"))
}

async fn download_bytes(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("download {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("download failed ({}) for {url}", resp.status()));
    }
    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("read body from {url}: {e}"))
}

fn apply_mirror(url: &str, mirror: &str) -> String {
    let m = mirror.trim().trim_end_matches('/');
    if m.is_empty() {
        url.to_string()
    } else {
        format!("{m}/{url}")
    }
}

pub fn find_expected_sha256(sums_text: &str, asset_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*').trim_start_matches("./");
        if file == asset_name || file.ends_with(&format!("/{asset_name}")) {
            return Some(hash.to_string());
        }
    }
    None
}

fn extract_concord_from_targz(bytes: &[u8], dst_bin: &Path) -> Result<(), String> {
    extract_named_from_targz(bytes, "concord", dst_bin)
}

fn extract_named_from_targz(bytes: &[u8], target_name: &str, dst_bin: &Path) -> Result<(), String> {
    let gz = GzDecoder::new(Cursor::new(bytes));
    let mut archive = Archive::new(gz);
    for entry in archive.entries().map_err(|e| format!("read tar: {e}"))? {
        let mut entry = entry.map_err(|e| format!("tar entry: {e}"))?;
        let path = entry.path().map_err(|e| format!("tar path: {e}"))?;
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if fname == target_name {
            let mut out = fs::File::create(dst_bin)
                .map_err(|e| format!("create staged binary: {e}"))?;
            std::io::copy(&mut entry, &mut out)
                .map_err(|e| format!("extract {target_name} binary: {e}"))?;
            return Ok(());
        }
    }
    Err(format!("release tarball does not contain '{target_name}'"))
}

pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    let parse = |s: &str| -> Option<(u64, u64, u64)> {
        let clean = s
            .trim()
            .trim_start_matches('v')
            .split(['-', '+'])
            .next()?;
        let mut parts = clean.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        Some((major, minor, patch))
    };
    match (parse(current), parse(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => !versions_match(current, latest),
    }
}

pub fn versions_match(current: &str, latest_tag: &str) -> bool {
    let norm = |s: &str| {
        s.trim()
            .strip_prefix("concord")
            .unwrap_or(s.trim())
            .trim()
            .trim_start_matches('v')
            .to_ascii_lowercase()
    };
    let a = norm(current);
    let b = norm(latest_tag);
    if a.is_empty() || a == "unknown" || b.is_empty() {
        return false;
    }
    a == b || a.contains(&b)
}

fn set_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o755));
    }
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256sums_parser_and_version_match() {
        let sums = "deadbeef1234  concord-v0.1.1.3-x86_64-unknown-linux-musl.tar.gz\n";
        assert_eq!(
            find_expected_sha256(sums, "concord-v0.1.1.3-x86_64-unknown-linux-musl.tar.gz"),
            Some("deadbeef1234".to_string())
        );
        assert!(versions_match("v0.1.1+3", "v0.1.1+3"));
        assert!(versions_match("concord v0.1.1+3", "v0.1.1+3"));
        assert!(!versions_match("v0.1.0+1", "v0.1.1+3"));
        assert!(!versions_match("unknown", "v0.1.1+3"));
        assert!(is_newer_semver("v0.2.0", "v0.2.1"));
        assert!(is_newer_semver("v0.2.0", "v0.3.0"));
        assert!(!is_newer_semver("v0.2.1", "v0.2.0"));
        assert!(!is_newer_semver("v0.2.0", "v0.2.0"));
    }
}
