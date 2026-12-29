use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{oneshot, Notify};
use tracing::{info, warn};

use crate::auth::generate_random_secret;
use crate::config::AppConfig;
use crate::store::{CheckResult, CheckWarning, Store};
use crate::synth::synthesize_server_config;
use crate::updater;

const MAX_CORE_LOGS: usize = 250;

#[derive(Debug, Clone, Serialize)]
pub struct CoreStatus {
    pub running: bool,
    pub pid: u32,
    #[serde(rename = "startedAt", skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(rename = "uptimeSeconds")]
    pub uptime_seconds: i64,
    #[serde(rename = "restartCount")]
    pub restart_count: i32,
    #[serde(rename = "concordVersion")]
    pub concord_version: String,
    #[serde(rename = "controlVersion")]
    pub control_version: String,
    #[serde(rename = "coreAddr")]
    pub core_addr: String,
    #[serde(rename = "memoryRssBytes")]
    pub memory_rss_bytes: u64,
    #[serde(rename = "controlRssBytes")]
    pub control_rss_bytes: u64,
    #[serde(rename = "activeInbounds")]
    pub active_inbounds: usize,
    #[serde(rename = "lastError", skip_serializing_if = "String::is_empty")]
    pub last_error: String,
    #[serde(rename = "lastCheck", skip_serializing_if = "Option::is_none")]
    pub last_check: Option<CheckResult>,
}

struct CoreRuntime {
    generation: u64,
    pid: Option<u32>,
    kill_tx: Option<oneshot::Sender<()>>,
    running: bool,
    stopping: bool,
    want_running: bool,
    started_at: Option<DateTime<Utc>>,
    started_instant: Option<Instant>,
    restart_count: i32,
    concord_ver: String,
    last_error: String,
    last_check: Option<CheckResult>,
    backoff: Duration,
    core_logs: VecDeque<String>,
}

pub struct CoreManager {
    cfg: AppConfig,
    store: Arc<Store>,
    internal_secret: String,
    active_cfg_path: PathBuf,
    runtime: RwLock<CoreRuntime>,
    stop_notify: Notify,
    http_client: reqwest::Client,
}

impl CoreManager {
    pub fn new(cfg: AppConfig, store: Arc<Store>) -> Result<Self, String> {
        fs::create_dir_all(&cfg.concord_dir)
            .map_err(|e| format!("create concord home dir: {e}"))?;
        fs::create_dir_all(&cfg.certs_dir)
            .map_err(|e| format!("create certs dir: {e}"))?;
        fs::create_dir_all(&cfg.state_dir)
            .map_err(|e| format!("create state dir: {e}"))?;

        updater::ensure_persisted_core(&cfg);

        let internal_secret = load_or_create_core_secret(&cfg.state_dir)?;
        let active_cfg_path = cfg.concord_dir.join("server-config.yaml");
        let concord_ver = detect_concord_version(&cfg);

        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .no_proxy()
            .build()
            .map_err(|e| format!("create http client: {e}"))?;

        Ok(Self {
            cfg,
            store,
            internal_secret,
            active_cfg_path,
            runtime: RwLock::new(CoreRuntime {
                generation: 0,
                pid: None,
                kill_tx: None,
                running: false,
                stopping: false,
                want_running: false,
                started_at: None,
                started_instant: None,
                restart_count: 0,
                concord_ver,
                last_error: String::new(),
                last_check: None,
                backoff: Duration::from_secs(1),
                core_logs: VecDeque::with_capacity(MAX_CORE_LOGS),
            }),
            stop_notify: Notify::new(),
            http_client,
        })
    }

    pub fn internal_secret(&self) -> &str {
        &self.internal_secret
    }

    pub fn core_addr(&self) -> &str {
        &self.cfg.core_addr
    }

    pub fn concord_dir(&self) -> &Path {
        &self.cfg.concord_dir
    }

    pub fn refresh_version(&self, fallback_tag: &str) {
        let detected = detect_concord_version(&self.cfg);
        let next = if detected != "unknown" {
            detected
        } else if !fallback_tag.is_empty() {
            fallback_tag.to_string()
        } else {
            detected
        };
        self.runtime.write().unwrap().concord_ver = next;
    }

    pub fn active_config_yaml(&self) -> String {
        let snap = self.store.snapshot();
        synthesize_server_config(&snap, &self.cfg.core_addr, &self.internal_secret)
            .unwrap_or_default()
    }

    pub fn logs(&self) -> Vec<String> {
        self.runtime
            .read()
            .unwrap()
            .core_logs
            .iter()
            .cloned()
            .collect()
    }

    pub fn status(&self) -> CoreStatus {
        let rt = self.runtime.read().unwrap();
        let uptime_seconds = rt
            .started_instant
            .map(|inst| inst.elapsed().as_secs() as i64)
            .unwrap_or(0);
        let core_rss = rt.pid.map(read_proc_rss_bytes).unwrap_or(0);
        let control_rss = read_proc_rss_bytes(std::process::id());
        let active_inbounds = self
            .store
            .snapshot()
            .inbounds
            .iter()
            .filter(|i| i.enabled)
            .count();

        CoreStatus {
            running: rt.running,
            pid: rt.pid.unwrap_or(0),
            started_at: rt.started_at,
            uptime_seconds,
            restart_count: rt.restart_count,
            concord_version: rt.concord_ver.clone(),
            control_version: self.cfg.version.clone(),
            core_addr: self.cfg.core_addr.clone(),
            memory_rss_bytes: core_rss,
            control_rss_bytes: control_rss,
            active_inbounds,
            last_error: rt.last_error.clone(),
            last_check: rt.last_check.clone(),
        }
    }

    pub async fn check_yaml(&self, yaml_content: &[u8]) -> Result<CheckResult, String> {
        let tmp_name = format!("check-{}.yaml", crate::store::new_id());
        let tmp_path = self.cfg.state_dir.join(tmp_name);
        fs::write(&tmp_path, yaml_content).map_err(|e| format!("write temp config: {e}"))?;

        let bin = self.cfg.active_core_binary();
        let run_future = updater::build_concord_command(&self.cfg, &bin)
            .arg("-t")
            .arg("-c")
            .arg(&tmp_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output();

        let result = tokio::time::timeout(Duration::from_secs(15), run_future).await;
        let _ = fs::remove_file(&tmp_path);

        match result {
            Ok(Ok(output)) => {
                let raw_out = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let raw_err = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let raw = if raw_out.is_empty() { raw_err } else { raw_out };
                let run_err = if output.status.success() {
                    None
                } else {
                    Some(format!("exit status {}", output.status))
                };
                Ok(parse_check_output(&raw, run_err.as_deref()))
            }
            Ok(Err(e)) => Ok(CheckResult {
                ok: false,
                error: format!("failed to run concord binary ({}): {e}", bin.display()),
                warnings: vec![],
            }),
            Err(_) => Ok(CheckResult {
                ok: false,
                error: "concord -t timed out after 15s".to_string(),
                warnings: vec![],
            }),
        }
    }

    pub async fn start(self: &Arc<Self>) -> (Option<CheckResult>, Result<(), String>) {
        let mut quarantine_warnings: Vec<CheckWarning> = Vec::new();
        let max_attempts = self
            .store
            .snapshot()
            .inbounds
            .iter()
            .filter(|i| i.enabled)
            .count()
            .saturating_add(1);

        let mut final_yaml = String::new();
        let mut final_check: Option<CheckResult> = None;

        for _ in 0..max_attempts {
            let snap = self.store.snapshot();
            let yaml = match synthesize_server_config(
                &snap,
                &self.cfg.core_addr,
                &self.internal_secret,
            ) {
                Ok(y) => y,
                Err(e) => return (None, Err(e)),
            };

            let mut check = match self.check_yaml(yaml.as_bytes()).await {
                Ok(c) => c,
                Err(e) => return (None, Err(e)),
            };

            if check.ok {
                if !quarantine_warnings.is_empty() {
                    check.warnings.extend(quarantine_warnings);
                }
                final_yaml = yaml;
                final_check = Some(check);
                break;
            }

            // Fault tolerance on cold boot/restart: if a specific inbound listener is rejected
            // by concord -t (e.g. an unsupported protocol in the current core release or a broken
            // cert reference), auto-disable just that inbound so all other healthy nodes still boot.
            let offender = find_offending_inbound(&snap.inbounds, &check.error);
            if let Some((offender_id, offender_name, offender_proto)) = offender {
                let err_detail = check.error.clone();
                let disabled = self
                    .store
                    .update(|d| {
                        if let Some(slot) = d.inbounds.iter_mut().find(|i| i.id == offender_id && i.enabled) {
                            slot.enabled = false;
                            slot.updated_at = Utc::now();
                            return Ok(true);
                        }
                        Ok(false)
                    })
                    .unwrap_or(false);

                if disabled {
                    let msg = format!(
                        "Auto-disabled incompatible inbound '{offender_name}' ({offender_proto}): {err_detail}"
                    );
                    warn!("{msg}");
                    self.push_log(format!("[panel] {msg}"));
                    quarantine_warnings.push(CheckWarning {
                        level: "warning".into(),
                        code: "inbound_auto_disabled".into(),
                        path: offender_name,
                        message: msg,
                    });
                    continue;
                }
            }

            let mut rt = self.runtime.write().unwrap();
            rt.last_check = Some(check.clone());
            rt.last_error = check.error.clone();
            return (Some(check.clone()), Err(check.error));
        }

        let Some(check) = final_check else {
            let err = "unable to validate server config after quarantining incompatible inbounds".to_string();
            let mut rt = self.runtime.write().unwrap();
            rt.last_error = err.clone();
            return (None, Err(err));
        };

        {
            let mut rt = self.runtime.write().unwrap();
            rt.last_check = Some(check.clone());
            rt.last_error.clear();
        }

        if let Err(e) = write_config_atomic(&self.active_cfg_path, final_yaml.as_bytes()) {
            return (Some(check), Err(e));
        }

        let res = self.spawn_child();
        (Some(check), res)
    }

    /// Re-synthesize config, run `concord -t`, write atomically, and hot-reload via REST API or SIGHUP.
    /// If validation or reload fails, previous config remains intact.
    pub async fn apply_and_reload(self: &Arc<Self>) -> (Option<CheckResult>, Result<(), String>) {
        let yaml = match synthesize_server_config(
            &self.store.snapshot(),
            &self.cfg.core_addr,
            &self.internal_secret,
        ) {
            Ok(y) => y,
            Err(e) => return (None, Err(e)),
        };

        let check = match self.check_yaml(yaml.as_bytes()).await {
            Ok(c) => c,
            Err(e) => return (None, Err(e)),
        };

        {
            let mut rt = self.runtime.write().unwrap();
            rt.last_check = Some(check.clone());
            if !check.ok {
                rt.last_error = check.error.clone();
                return (Some(check.clone()), Err(check.error));
            }
        }

        let backup = fs::read(&self.active_cfg_path).ok();
        if let Err(e) = write_config_atomic(&self.active_cfg_path, yaml.as_bytes()) {
            return (Some(check), Err(e));
        }

        let is_running = self.runtime.read().unwrap().running;
        if !is_running {
            let res = self.spawn_child();
            return (Some(check), res);
        }

        // Try Concord REST API hot reload first
        let url = format!("http://{}/configs?force=true", self.cfg.core_addr);
        let body = serde_json::json!({
            "path": self.active_cfg_path.to_string_lossy().to_string()
        });
        let rest_res = self
            .http_client
            .put(&url)
            .bearer_auth(&self.internal_secret)
            .json(&body)
            .send()
            .await;

        match rest_res {
            Ok(resp) if resp.status().is_success() => {
                self.runtime.write().unwrap().last_error.clear();
                info!("Concord core hot-reloaded via REST API");
                (Some(check), Ok(()))
            }
            Ok(resp) => {
                let status = resp.status();
                let txt = resp.text().await.unwrap_or_default();
                let msg = format!("core rejected reload ({status}): {txt}");
                if let Some(prev) = backup {
                    let _ = write_config_atomic(&self.active_cfg_path, &prev);
                }
                self.runtime.write().unwrap().last_error = msg.clone();
                (Some(check), Err(msg))
            }
            Err(_) => {
                // Fallback to SIGHUP on Unix
                let pid = self.runtime.read().unwrap().pid;
                if let Some(p) = pid {
                    if send_sighup(p) {
                        self.runtime.write().unwrap().last_error.clear();
                        info!("Concord core reloaded via SIGHUP (pid={p})");
                        return (Some(check), Ok(()));
                    }
                }
                // Fallback to restart
                self.stop().await;
                let res = self.spawn_child();
                (Some(check), res)
            }
        }
    }

    pub async fn restart(self: &Arc<Self>) -> (Option<CheckResult>, Result<(), String>) {
        self.stop().await;
        self.start().await
    }

    pub async fn stop(&self) {
        let kill_tx = {
            let mut rt = self.runtime.write().unwrap();
            rt.want_running = false;
            rt.stopping = true;
            rt.kill_tx.take()
        };
        self.stop_notify.notify_waiters();
        if let Some(tx) = kill_tx {
            let _ = tx.send(());
        }
        // Wait briefly for child cleanup
        for _ in 0..25 {
            if !self.runtime.read().unwrap().running {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let mut rt = self.runtime.write().unwrap();
        rt.stopping = false;
    }

    pub async fn close(&self) {
        self.stop().await;
    }

    /// Background task that polls Concord's `/connections` endpoint every 15s and
    /// persists cumulative traffic deltas into `store.json` without heavy WS traffic.
    pub fn start_traffic_collector(self: &Arc<Self>) {
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            let mut last_up: u64 = 0;
            let mut last_down: u64 = 0;
            let mut interval = tokio::time::interval(Duration::from_secs(15));
            loop {
                interval.tick().await;
                if !mgr.runtime.read().unwrap().running {
                    last_up = 0;
                    last_down = 0;
                    continue;
                }
                let url = format!("http://{}/connections", mgr.cfg.core_addr);
                let Ok(resp) = mgr
                    .http_client
                    .get(&url)
                    .bearer_auth(&mgr.internal_secret)
                    .send()
                    .await
                else {
                    continue;
                };
                if !resp.status().is_success() {
                    continue;
                }
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    let up = json
                        .get("uploadTotal")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    let down = json
                        .get("downloadTotal")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    let du = if up >= last_up { up - last_up } else { up };
                    let dd = if down >= last_down { down - last_down } else { down };
                    last_up = up;
                    last_down = down;
                    if du > 0 || dd > 0 {
                        mgr.store.add_traffic(du, dd);
                    }
                }
            }
        });
    }

    fn spawn_child(self: &Arc<Self>) -> Result<(), String> {
        let bin = self.cfg.active_core_binary();
        let mut cmd = updater::build_concord_command(&self.cfg, &bin);
        cmd.arg("run")
            .arg("-d")
            .arg(&self.cfg.concord_dir)
            .arg("-c")
            .arg(&self.active_cfg_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("spawn concord ({}): {e}", bin.display()))?;

        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (kill_tx, mut kill_rx) = oneshot::channel::<()>();

        let gen = {
            let mut rt = self.runtime.write().unwrap();
            rt.generation += 1;
            rt.pid = pid;
            rt.kill_tx = Some(kill_tx);
            rt.running = true;
            rt.stopping = false;
            rt.want_running = true;
            rt.started_at = Some(Utc::now());
            rt.started_instant = Some(Instant::now());
            rt.last_error.clear();
            rt.generation
        };

        if let Some(out) = stdout {
            let mgr = Arc::clone(self);
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    mgr.push_log(line);
                }
            });
        }
        if let Some(err) = stderr {
            let mgr = Arc::clone(self);
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    mgr.push_log(line);
                }
            });
        }

        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            let exit_status = tokio::select! {
                _ = &mut kill_rx => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    None
                }
                st = child.wait() => Some(st),
            };

            let should_restart = {
                let mut rt = mgr.runtime.write().unwrap();
                if rt.generation != gen {
                    return;
                }
                rt.running = false;
                rt.pid = None;
                rt.kill_tx = None;
                if let Some(Ok(st)) = exit_status {
                    if !st.success() && !rt.stopping {
                        rt.last_error = format!("concord exited with {st}");
                    }
                }
                let ran_long = rt
                    .started_instant
                    .is_some_and(|t| t.elapsed() > Duration::from_secs(30));
                if ran_long {
                    rt.backoff = Duration::from_secs(1);
                }
                let restart = rt.want_running && !rt.stopping;
                if restart {
                    rt.restart_count += 1;
                }
                restart
            };

            if should_restart {
                let delay = {
                    let mut rt = mgr.runtime.write().unwrap();
                    let d = rt.backoff;
                    rt.backoff = (rt.backoff * 2).min(Duration::from_secs(30));
                    d
                };
                warn!("Concord core exited unexpectedly; restarting in {}s...", delay.as_secs());
                tokio::select! {
                    _ = tokio::time::sleep(delay) => {}
                    _ = mgr.stop_notify.notified() => return,
                }
                if mgr.runtime.read().unwrap().want_running {
                    let _ = mgr.spawn_child();
                }
            }
        });

        Ok(())
    }

    fn push_log(&self, line: String) {
        let mut rt = self.runtime.write().unwrap();
        if rt.core_logs.len() >= MAX_CORE_LOGS {
            rt.core_logs.pop_front();
        }
        rt.core_logs.push_back(line);
    }
}

fn load_or_create_core_secret(state_dir: &Path) -> Result<String, String> {
    let p = state_dir.join("core_secret");
    if p.exists() {
        let s = fs::read_to_string(&p)
            .map_err(|e| format!("read core_secret: {e}"))?
            .trim()
            .to_string();
        if !s.is_empty() {
            return Ok(s);
        }
    }
    let s = generate_random_secret(32);
    fs::write(&p, format!("{s}\n")).map_err(|e| format!("write core_secret: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o600));
    }
    Ok(s)
}

fn detect_concord_version(cfg: &AppConfig) -> String {
    if let Ok(v) = fs::read_to_string(cfg.persisted_version_path()) {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let bin = cfg.active_core_binary();
    if let Some(v) = updater::probe_binary_version(cfg, &bin) {
        return v;
    }
    if let Some(seed_dir) = &cfg.seed_dir {
        if let Ok(v) = fs::read_to_string(seed_dir.join("concord-version")) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    "unknown".to_string()
}

fn write_config_atomic(path: &Path, content: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("yaml.tmp");
    fs::write(&tmp, content).map_err(|e| format!("write temp config: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| format!("rename config: {e}"))?;
    Ok(())
}

fn parse_check_output(raw: &str, run_err: Option<&str>) -> CheckResult {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
            return CheckResult {
                ok: false,
                error: err.to_string(),
                warnings: vec![],
            };
        }
        let warnings = v
            .get("warnings")
            .and_then(|w| serde_json::from_value::<Vec<CheckWarning>>(w.clone()).ok())
            .unwrap_or_default();
        return CheckResult {
            ok: run_err.is_none(),
            error: run_err.unwrap_or_default().to_string(),
            warnings,
        };
    }
    CheckResult {
        ok: run_err.is_none(),
        error: if raw.is_empty() {
            run_err.unwrap_or_default().to_string()
        } else {
            raw.to_string()
        },
        warnings: vec![],
    }
}

#[cfg(unix)]
fn send_sighup(pid: u32) -> bool {
    unsafe { libc::kill(pid as libc::pid_t, libc::SIGHUP) == 0 }
}

#[cfg(not(unix))]
fn send_sighup(_pid: u32) -> bool {
    false
}

pub fn read_proc_rss_bytes(pid: u32) -> u64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(status) = fs::read_to_string(format!("/proc/{pid}/status")) {
            for line in status.lines() {
                if let Some(rest) = line.strip_prefix("VmRSS:") {
                    if let Some(kb) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|n| n.parse::<u64>().ok())
                    {
                        return kb * 1024;
                    }
                }
            }
        }
    }
    let _ = pid;
    0
}

/// Extract a 0-based listener index from concord `-t` errors such as:
/// - `listener 5: unsupport proxy type: naive`
/// - `listeners[5]: ...`
fn parse_failing_listener_index(err: &str) -> Option<usize> {
    let lower = err.to_ascii_lowercase();
    for prefix in ["listener ", "listeners["] {
        if let Some(pos) = lower.find(prefix) {
            let rest = &lower[pos + prefix.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                if let Ok(idx) = digits.parse::<usize>() {
                    return Some(idx);
                }
            }
        }
    }
    None
}

/// Extract an unsupported proxy type from concord `-t` errors such as:
/// - `unsupport proxy type: naive`
/// - `unsupported proxy type: naive`
fn parse_unsupported_proxy_type(err: &str) -> Option<String> {
    let lower = err.to_ascii_lowercase();
    for marker in ["unsupport proxy type:", "unsupported proxy type:"] {
        if let Some(pos) = lower.find(marker) {
            let rest = lower[pos + marker.len()..].trim();
            let token: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .collect();
            if !token.is_empty() {
                return Some(token);
            }
        }
    }
    None
}

fn find_offending_inbound(
    inbounds: &[crate::store::Inbound],
    err: &str,
) -> Option<(String, String, String)> {
    if let Some(idx) = parse_failing_listener_index(err) {
        if let Some(inb) = inbounds.iter().filter(|i| i.enabled).nth(idx) {
            return Some((
                inb.id.clone(),
                inb.name.clone(),
                inb.protocol.as_str().to_string(),
            ));
        }
    }
    if let Some(proto) = parse_unsupported_proxy_type(err) {
        if let Some(inb) = inbounds
            .iter()
            .find(|i| i.enabled && i.protocol.as_str() == proto)
        {
            return Some((
                inb.id.clone(),
                inb.name.clone(),
                inb.protocol.as_str().to_string(),
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_failing_listener_index_and_proto() {
        assert_eq!(
            parse_failing_listener_index("listener 5: unsupport proxy type: naive"),
            Some(5)
        );
        assert_eq!(
            parse_failing_listener_index("yaml: unmarshal errors: listeners[2]: bad field"),
            Some(2)
        );
        assert_eq!(
            parse_failing_listener_index("general config error"),
            None
        );
        assert_eq!(
            parse_unsupported_proxy_type("listener 5: unsupport proxy type: naive"),
            Some("naive".to_string())
        );
        assert_eq!(
            parse_unsupported_proxy_type("unsupported proxy type: hysteria2"),
            Some("hysteria2".to_string())
        );
    }
}
