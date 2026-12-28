use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

use axum::http::{header, HeaderMap};
use chrono::Utc;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE_NAME: &str = "concord_server_session";
const SESSION_TTL_SECS: i64 = 7 * 24 * 3600;
const MAX_LOGIN_FAILURES: u32 = 5;
const LOCKOUT_DURATION: Duration = Duration::from_secs(15 * 60);

struct FailRecord {
    count: u32,
    locked_until: Option<Instant>,
    last_attempt: Instant,
}

pub struct AuthManager {
    secret_path: PathBuf,
    signing_key: Vec<u8>,
    secret: RwLock<String>,
    no_auth: bool,
    from_env: bool,
    generated_new: bool,
    rate_limit: Mutex<HashMap<String, FailRecord>>,
}

impl AuthManager {
    pub fn new(state_dir: PathBuf, env_secret: String, no_auth: bool) -> Result<Self, String> {
        fs::create_dir_all(&state_dir)
            .map_err(|e| format!("create state dir for auth: {e}"))?;

        let secret_path = state_dir.join("web_secret");
        let signing_key_path = state_dir.join("session_key");

        let signing_key = load_or_create_signing_key(&signing_key_path)?;

        let mut from_env = false;
        let mut generated_new = false;
        let resolved_secret = if !env_secret.is_empty() {
            from_env = true;
            env_secret
        } else if secret_path.exists() {
            let existing = fs::read_to_string(&secret_path)
                .map_err(|e| format!("read web_secret: {e}"))?
                .trim()
                .to_string();
            if existing.is_empty() {
                generated_new = true;
                let s = generate_random_secret(20);
                write_secret_file(&secret_path, &s)?;
                s
            } else {
                existing
            }
        } else {
            generated_new = true;
            let s = generate_random_secret(20);
            write_secret_file(&secret_path, &s)?;
            s
        };

        Ok(Self {
            secret_path,
            signing_key,
            secret: RwLock::new(resolved_secret),
            no_auth,
            from_env,
            generated_new,
            rate_limit: Mutex::new(HashMap::new()),
        })
    }

    pub fn auth_enabled(&self) -> bool {
        !self.no_auth
    }

    pub fn from_env(&self) -> bool {
        self.from_env
    }

    pub fn generated_new(&self) -> bool {
        self.generated_new
    }

    pub fn current_secret(&self) -> String {
        self.secret.read().unwrap().clone()
    }

    pub fn check_rate_limit(&self, client_key: &str) -> Result<(), u64> {
        let mut map = self.rate_limit.lock().unwrap();
        let now = Instant::now();
        // Periodically prune stale entries so memory stays bounded on low-RAM VPS
        if map.len() > 256 {
            map.retain(|_, v| now.duration_since(v.last_attempt) < Duration::from_secs(3600));
        }
        if let Some(rec) = map.get(client_key) {
            if let Some(until) = rec.locked_until {
                if now < until {
                    return Err(until.duration_since(now).as_secs().max(1));
                }
            }
        }
        Ok(())
    }

    pub fn record_failure(&self, client_key: &str) {
        let mut map = self.rate_limit.lock().unwrap();
        let now = Instant::now();
        let rec = map.entry(client_key.to_string()).or_insert(FailRecord {
            count: 0,
            locked_until: None,
            last_attempt: now,
        });
        if rec.locked_until.is_some_and(|u| now >= u) {
            rec.count = 0;
            rec.locked_until = None;
        }
        rec.count += 1;
        rec.last_attempt = now;
        if rec.count >= MAX_LOGIN_FAILURES {
            rec.locked_until = Some(now + LOCKOUT_DURATION);
        }
    }

    pub fn clear_failures(&self, client_key: &str) {
        let mut map = self.rate_limit.lock().unwrap();
        map.remove(client_key);
    }

    pub fn verify_secret(&self, candidate: &str) -> bool {
        if self.no_auth {
            return true;
        }
        let expected = self.secret.read().unwrap();
        ct_eq(candidate.as_bytes(), expected.as_bytes())
    }

    pub fn update_secret(&self, new_secret: &str) -> Result<(), String> {
        if self.from_env {
            return Err(
                "Web secret is managed by CONCORD_WEB_SECRET env var; edit /etc/concord-server/env and restart."
                    .to_string(),
            );
        }
        let trimmed = new_secret.trim();
        if trimmed.len() < 8 {
            return Err("Secret must be at least 8 characters long".to_string());
        }
        write_secret_file(&self.secret_path, trimmed)?;
        *self.secret.write().unwrap() = trimmed.to_string();
        Ok(())
    }

    pub fn issue_session_token(&self) -> String {
        let exp = Utc::now().timestamp() + SESSION_TTL_SECS;
        let payload = format!("v1.{exp}");
        let sig = self.sign(&payload);
        format!("{payload}.{sig}")
    }

    pub fn verify_session_token(&self, token: &str) -> bool {
        if self.no_auth {
            return true;
        }
        let mut parts = token.split('.');
        let (Some(ver), Some(exp_str), Some(sig), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        if ver != "v1" {
            return false;
        }
        let Ok(exp) = exp_str.parse::<i64>() else {
            return false;
        };
        if Utc::now().timestamp() > exp {
            return false;
        }
        let payload = format!("{ver}.{exp_str}");
        let expected = self.sign(&payload);
        ct_eq(sig.as_bytes(), expected.as_bytes())
    }

    pub fn is_authorized(&self, headers: &HeaderMap, query_token: Option<&str>) -> bool {
        if self.no_auth {
            return true;
        }
        if let Some(auth_val) = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
        {
            if let Some(bearer) = auth_val.strip_prefix("Bearer ").or_else(|| auth_val.strip_prefix("bearer ")) {
                let b = bearer.trim();
                if self.verify_secret(b) || self.verify_session_token(b) {
                    return true;
                }
            }
        }
        if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
            for part in cookie_hdr.split(';') {
                if let Some((k, v)) = part.trim().split_once('=') {
                    if k.trim() == SESSION_COOKIE_NAME && self.verify_session_token(v.trim()) {
                        return true;
                    }
                }
            }
        }
        if let Some(tok) = query_token {
            if self.verify_secret(tok) || self.verify_session_token(tok) {
                return true;
            }
        }
        false
    }

    pub fn build_session_cookie(&self, token: &str, secure: bool, path: &str) -> String {
        let cookie_path = if path.is_empty() { "/" } else { path };
        let secure_flag = if secure { "; Secure" } else { "" };
        format!(
            "{SESSION_COOKIE_NAME}={token}; Path={cookie_path}; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECS}{secure_flag}"
        )
    }

    pub fn build_clear_cookie(&self, path: &str) -> String {
        let cookie_path = if path.is_empty() { "/" } else { path };
        format!(
            "{SESSION_COOKIE_NAME}=; Path={cookie_path}; HttpOnly; SameSite=Lax; Max-Age=0"
        )
    }

    fn sign(&self, payload: &str) -> String {
        let secret_now = self.secret.read().unwrap();
        let mut mac = HmacSha256::new_from_slice(&self.signing_key)
            .expect("HMAC accepts key of any size");
        mac.update(payload.as_bytes());
        mac.update(b":");
        mac.update(secret_now.as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }
}

pub fn generate_random_secret(len: usize) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut rng = rand::thread_rng();
    let mut bytes = vec![0u8; len];
    rng.fill_bytes(&mut bytes);
    bytes
        .into_iter()
        .map(|b| ALPHABET[(b as usize) % ALPHABET.len()] as char)
        .collect()
}

fn load_or_create_signing_key(path: &PathBuf) -> Result<Vec<u8>, String> {
    if path.exists() {
        let raw = fs::read_to_string(path).map_err(|e| format!("read session_key: {e}"))?;
        if let Ok(bytes) = hex::decode(raw.trim()) {
            if bytes.len() >= 32 {
                return Ok(bytes);
            }
        }
    }
    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    write_secret_file(path, &hex::encode(key))?;
    Ok(key.to_vec())
}

fn write_secret_file(path: &PathBuf, content: &str) -> Result<(), String> {
    fs::write(path, format!("{content}\n")).map_err(|e| format!("write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.ct_eq(b).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_auth_session_and_rate_limit() {
        let dir = tempdir().unwrap();
        let mgr = AuthManager::new(dir.path().to_path_buf(), String::new(), false).unwrap();
        assert!(mgr.generated_new());
        let secret = mgr.current_secret();
        assert!(mgr.verify_secret(&secret));
        assert!(!mgr.verify_secret("wrong"));

        let tok = mgr.issue_session_token();
        assert!(mgr.verify_session_token(&tok));

        for _ in 0..MAX_LOGIN_FAILURES {
            mgr.record_failure("1.2.3.4");
        }
        assert!(mgr.check_rate_limit("1.2.3.4").is_err());
        mgr.clear_failures("1.2.3.4");
        assert!(mgr.check_rate_limit("1.2.3.4").is_ok());
    }
}
