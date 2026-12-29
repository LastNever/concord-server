pub mod proxy;
pub mod spa;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, Method, Request, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;

use crate::auth::{generate_random_secret, AuthManager};
use crate::certs::{
    resolve_apply_domain, CertManager, IssueAcmeRequest, LocalSyncCertRequest, SelfSignedRequest,
    UploadCertRequest,
};
use crate::config::AppConfig;
use crate::core::CoreManager;
use crate::crypto::{
    derive_reality_public_key, generate_reality_keypair, generate_ss2022_key, generate_uuid,
};
use crate::store::{new_id, Inbound, ProtocolType, ServerSettings, Store, StoreData};
use crate::synth::{
    build_base64_uri_subscription, build_clash_subscription, export_inbound_clients,
};
use crate::sysinfo::{
    apply_bbr_and_quic_tuning, apply_port_hopping_rules, build_firewall_guide, collect_metrics,
    detect_global_ipv6_addresses, disable_bbr_and_quic_tuning, sync_inbound_firewall,
    FirewallActionResult,
};
use crate::updater::{
    check_panel_update, check_upstream_update, upgrade_core, upgrade_panel, CoreUpgradeRequest,
};

#[derive(Clone)]
pub struct AppState {
    pub cfg: AppConfig,
    pub auth: Arc<AuthManager>,
    pub store: Arc<Store>,
    pub core: Arc<CoreManager>,
    pub certs: Arc<CertManager>,
    /// Live panel TLS config for hot-switching certs without restart.
    /// None when panel serves plain HTTP (reverse-proxy mode); switching
    /// HTTP<->HTTPS then requires a restart (reported via API).
    pub panel_tls_config: Option<axum_server::tls_rustls::RustlsConfig>,
    /// Current panel cert/key paths, watched for hot-reload.
    pub panel_tls_paths:
        Arc<std::sync::Mutex<Option<(std::path::PathBuf, std::path::PathBuf)>>>,
    /// Effective panel TLS mode at startup (after env/store/default resolution)
    pub panel_tls_effective_mode: String,
}

pub fn build_router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/api/auth/secret", put(update_secret))
        .route("/api/overview", get(get_overview))
        .route("/api/inbounds", get(list_inbounds).post(create_inbound))
        .route(
            "/api/inbounds/{id}",
            put(update_inbound).delete(delete_inbound),
        )
        .route("/api/inbounds/{id}/toggle", post(toggle_inbound))
        .route("/api/inbounds/{id}/export", get(export_inbound))
        .route("/api/crypto/reality", post(gen_reality))
        .route("/api/crypto/uuid", post(gen_uuid))
        .route("/api/crypto/password", post(gen_password))
        .route("/api/certs", get(list_certs))
        .route("/api/certs/acme", post(issue_acme_cert))
        .route("/api/certs/local-sync", post(link_local_cert))
        .route("/api/certs/manual", post(upload_manual_cert))
        .route("/api/certs/self-signed", post(create_self_signed_cert))
        .route("/api/certs/unapply", post(unapply_cert))
        .route("/api/certs/{domain}/apply", post(apply_cert))
        .route("/api/certs/{domain}/renew", post(renew_cert))
        .route("/api/certs/{domain}", delete(delete_cert))
        .route("/api/system/metrics", get(get_metrics))
        .route("/api/system/bbr", post(apply_bbr).delete(disable_bbr))
        .route("/api/system/firewall", get(get_firewall))
        .route("/api/system/port-hopping", post(apply_port_hopping))
        .route("/api/settings", get(get_settings).put(update_settings))
        .route("/api/panel-tls", get(get_panel_tls).put(update_panel_tls))
        .route("/api/settings/rotate-sub-token", post(rotate_sub_token))
        .route("/api/traffic/reset", post(reset_traffic))
        .route("/api/core/status", get(get_core_status))
        .route("/api/core/update-check", get(check_core_update))
        .route("/api/core/upgrade", post(handle_core_upgrade))
        .route("/api/panel/update-check", get(handle_panel_update_check))
        .route("/api/panel/upgrade", post(handle_panel_upgrade))
        .route("/api/core/reload", post(reload_core))
        .route("/api/core/restart", post(restart_core))
        .route("/api/core/config", get(get_core_config))
        .route("/api/core/logs", get(get_core_logs))
        .route(
            "/api/core/connections",
            get(get_connections).delete(close_all_connections),
        )
        .route("/api/core/connections/{id}", delete(close_connection))
        .route("/api/core/ws/traffic", get(ws_traffic))
        .route("/api/core/ws/logs", get(ws_logs))
        .route("/api/backup", get(download_backup))
        .route("/api/restore", post(restore_backup))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ));

    let inner = Router::new()
        .route("/", get(spa_handler))
        .route("/api/health", get(health))
        .route("/api/auth/status", get(auth_status))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
        .route("/sub/{token}", get(serve_subscription))
        .merge(protected)
        .fallback(spa_handler)
        .with_state(state.clone());

    let base_path = state.cfg.base_path.clone();
    if base_path.is_empty() {
        inner
    } else {
        // Secret base path mode: root and unknown prefixes return clean 404 (anti-probing).
        // Handle both /<base_path> (via nest) and /<base_path>/ explicitly for Axum 0.8.
        let slash_path = format!("{base_path}/");
        Router::new()
            .route(&slash_path, get(spa_handler).with_state(state.clone()))
            .nest(&base_path, inner)
            .route(
                "/sub/{token}",
                get(serve_subscription).with_state(state.clone()),
            )
            .fallback(|| async { StatusCode::NOT_FOUND })
    }
}

/// Plain-HTTP fallback router used on the HTTPS listener port when a non-TLS client connects:
/// - ONLY serves `GET /sub/{token}` (and `<base_path>/sub/{token}`) when `settings.sub_allow_http` is enabled.
/// - Redirects browser GET requests to `https://...` (308) and rejects `/api/*` or non-GET with 426 so
///   login credentials and admin API calls are NEVER accepted over plain HTTP.
pub fn build_plain_http_fallback_router(state: AppState) -> Router {
    let base_path = state.cfg.base_path.clone();
    let mut r = Router::new()
        .route("/sub/{token}", get(serve_subscription_over_http))
        .fallback(plain_http_fallback_handler);
    if !base_path.is_empty() {
        let prefixed = format!("{base_path}/sub/{{token}}");
        r = r.route(&prefixed, get(serve_subscription_over_http));
    }
    r.with_state(state)
}

async fn serve_subscription_over_http(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if !state.store.snapshot().settings.sub_allow_http {
        return (
            StatusCode::UPGRADE_REQUIRED,
            "Plain HTTP subscription is disabled; use HTTPS or enable HTTP subscription fallback in panel settings.",
        )
            .into_response();
    }
    serve_subscription(State(state), Path(token), Query(q), headers).await
}

async fn plain_http_fallback_handler(
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if method == Method::GET && !uri.path().contains("/api/") {
        if let Some(host) = headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|h| !h.is_empty())
        {
            let pq = uri.path_and_query().map(|x| x.as_str()).unwrap_or("/");
            let target = format!("https://{host}{pq}");
            if let Ok(hv) = axum::http::HeaderValue::from_str(&target) {
                let mut resp = StatusCode::PERMANENT_REDIRECT.into_response();
                resp.headers_mut().insert(header::LOCATION, hv);
                return resp;
            }
        }
    }
    err_json(StatusCode::UPGRADE_REQUIRED, "HTTPS is required")
}

async fn auth_middleware(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let tok = q.get("token").map(String::as_str);
    if !state.auth.is_authorized(req.headers(), tok) {
        return err_json(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    next.run(req).await
}

async fn spa_handler(State(state): State<AppState>, uri: Uri) -> Response {
    spa::serve_spa(uri, &state.cfg.base_path).await
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "ok": true }))
}

async fn auth_status(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    let authed = state.auth.is_authorized(&headers, None);
    Json(serde_json::json!({
        "authEnabled": state.auth.auth_enabled(),
        "authenticated": authed,
        "fromEnv": state.auth.from_env(),
        "basePath": state.cfg.base_path,
    }))
}

#[derive(Deserialize)]
struct LoginReq {
    secret: String,
}

async fn auth_login(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LoginReq>,
) -> Response {
    let client_ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| addr.ip().to_string());

    if let Err(wait_secs) = state.auth.check_rate_limit(&client_ip) {
        return err_json(
            StatusCode::TOO_MANY_REQUESTS,
            &format!("Too many failed attempts. Try again in {wait_secs}s."),
        );
    }

    if !state.auth.verify_secret(&req.secret) {
        state.auth.record_failure(&client_ip);
        return err_json(StatusCode::UNAUTHORIZED, "invalid secret");
    }

    state.auth.clear_failures(&client_ip);
    let token = state.auth.issue_session_token();
    let is_https = state.panel_tls_effective_mode != "off"
        || headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("https"));
    let cookie = state
        .auth
        .build_session_cookie(&token, is_https, &state.cfg.base_path);

    let mut resp = Json(serde_json::json!({ "ok": true, "token": token })).into_response();
    if let Ok(hv) = axum::http::HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    resp
}

async fn auth_logout(State(state): State<AppState>) -> Response {
    let cookie = state.auth.build_clear_cookie(&state.cfg.base_path);
    let mut resp = Json(serde_json::json!({ "ok": true })).into_response();
    if let Ok(hv) = axum::http::HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    resp
}

#[derive(Deserialize)]
struct UpdateSecretReq {
    #[serde(rename = "currentSecret")]
    current_secret: String,
    #[serde(rename = "newSecret")]
    new_secret: String,
}

async fn update_secret(
    State(state): State<AppState>,
    Json(req): Json<UpdateSecretReq>,
) -> Response {
    if !state.auth.verify_secret(&req.current_secret) {
        return err_json(StatusCode::BAD_REQUEST, "current secret does not match");
    }
    match state.auth.update_secret(&req.new_secret) {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn get_overview(State(state): State<AppState>) -> impl IntoResponse {
    let snap = state.store.snapshot();
    let core_status = state.core.status();
    let metrics = collect_metrics();
    Json(serde_json::json!({
        "core": core_status,
        "system": metrics,
        "traffic": snap.traffic,
        "inboundsTotal": snap.inbounds.len(),
        "inboundsEnabled": snap.inbounds.iter().filter(|i| i.enabled).count(),
        "certsTotal": snap.certs.len(),
        "acmeAvailable": state.certs.acme_sh_available().is_some(),
        "basePath": state.cfg.base_path,
        "bindHost": state.cfg.bind_host,
        "webPort": state.cfg.web_port,
        "serverName": snap.settings.server_name,
        "publicHost": snap.settings.public_host,
        "appliedCertDomain": snap.settings.applied_cert_domain,
        "appliedDomain": snap.settings.applied_domain,
    }))
}

async fn list_inbounds(State(state): State<AppState>) -> impl IntoResponse {
    let snap = state.store.snapshot();
    let detected_ipv6 = detect_global_ipv6_addresses()
        .into_iter()
        .next()
        .unwrap_or_default();
    Json(serde_json::json!({
        "inbounds": snap.inbounds,
        "publicHost": snap.settings.public_host,
        "appliedCertDomain": snap.settings.applied_cert_domain,
        "appliedDomain": snap.settings.applied_domain,
        "detectedIpv6": detected_ipv6,
    }))
}

#[derive(Deserialize, Default)]
struct CreateInboundQuery {
    #[serde(default, rename = "alsoIpv6")]
    also_ipv6: bool,
    #[serde(default, rename = "ipv6Port")]
    ipv6_port: String,
    #[serde(default, rename = "ipv6Host")]
    ipv6_host: String,
}

async fn create_inbound(
    State(state): State<AppState>,
    Query(q): Query<CreateInboundQuery>,
    Json(mut incoming): Json<Inbound>,
) -> Response {
    if let Err(e) = normalize_and_validate_inbound(&mut incoming) {
        return err_json(StatusCode::BAD_REQUEST, &e);
    }

    let applied_self_signed = {
        let s = state.store.snapshot().settings;
        if !s.applied_cert_domain.is_empty() {
            state
                .certs
                .get(&s.applied_cert_domain)
                .ok()
                .and_then(|v| v.info)
                .is_some_and(|i| i.is_self_signed)
        } else {
            false
        }
    };

    let detected_ipv6 = if q.also_ipv6 && q.ipv6_host.trim().is_empty() {
        detect_global_ipv6_addresses()
            .into_iter()
            .next()
            .unwrap_or_default()
    } else {
        q.ipv6_host.trim().to_string()
    };

    let now = Utc::now();
    incoming.id = new_id();
    incoming.created_at = now;
    incoming.updated_at = now;

    let (created, created_v6) = match state.store.update(|d| {
        if d.inbounds.iter().any(|i| i.name == incoming.name) {
            return Err(format!("inbound name '{}' already exists", incoming.name));
        }
        enforce_applied_cert_on_inbound(&mut incoming, &d.settings, applied_self_signed);
        d.inbounds.push(incoming.clone());

        let mut v6_opt = None;
        if q.also_ipv6 && incoming.ip_family != "ipv6" {
            d.settings.ipv6 = true;
            let v6_name = unique_inbound_name(&d.inbounds, &format!("{}-v6", incoming.name));
            let v6_port = if !q.ipv6_port.trim().is_empty() {
                q.ipv6_port.trim().to_string()
            } else {
                pick_next_free_port(&d.inbounds, &incoming.port)
            };
            let mut v6 = incoming.clone();
            v6.id = new_id();
            v6.name = v6_name;
            v6.remark = if incoming.remark.trim().is_empty() {
                format!("{}-IPv6", incoming.name)
            } else {
                format!("{}-IPv6", incoming.remark.trim())
            };
            v6.ip_family = "ipv6".into();
            v6.listen = "::".into();
            v6.port = v6_port;
            v6.port_hopping = String::new();
            v6.public_host = detected_ipv6.clone();
            v6.created_at = now;
            v6.updated_at = now;
            enforce_applied_cert_on_inbound(&mut v6, &d.settings, applied_self_signed);
            d.inbounds.push(v6.clone());
            v6_opt = Some(v6);
        }
        Ok((incoming, v6_opt))
    }) {
        Ok(pair) => pair,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, &e),
    };

    let (check, reload_res) = state.core.apply_and_reload().await;
    let snap = state.store.snapshot();
    let firewall = if snap.settings.auto_manage_firewall {
        let mut fw = sync_inbound_firewall(None, Some(&created), &snap.inbounds);
        if let Some(ref v6) = created_v6 {
            let fw2 = sync_inbound_firewall(None, Some(v6), &snap.inbounds);
            merge_firewall_results(&mut fw, fw2);
        }
        fw
    } else {
        FirewallActionResult::default()
    };
    Json(serde_json::json!({
        "inbound": created,
        "ipv6Inbound": created_v6,
        "reloaded": reload_res.is_ok(),
        "reloadError": reload_res.err().unwrap_or_default(),
        "check": check,
        "firewall": firewall,
    }))
    .into_response()
}

async fn update_inbound(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(mut incoming): Json<Inbound>,
) -> Response {
    if let Err(e) = normalize_and_validate_inbound(&mut incoming) {
        return err_json(StatusCode::BAD_REQUEST, &e);
    }
    let applied_self_signed = {
        let s = state.store.snapshot().settings;
        if !s.applied_cert_domain.is_empty() {
            state
                .certs
                .get(&s.applied_cert_domain)
                .ok()
                .and_then(|v| v.info)
                .is_some_and(|i| i.is_self_signed)
        } else {
            false
        }
    };
    let (previous, updated) = match state.store.update(|d| {
        if d.inbounds
            .iter()
            .any(|i| i.id != id && i.name == incoming.name)
        {
            return Err(format!("inbound name '{}' already exists", incoming.name));
        }
        let Some(idx) = d.inbounds.iter().position(|i| i.id == id) else {
            return Err("inbound not found".into());
        };
        let prev = d.inbounds[idx].clone();
        incoming.id = prev.id.clone();
        incoming.created_at = prev.created_at;
        incoming.updated_at = Utc::now();
        enforce_applied_cert_on_inbound(&mut incoming, &d.settings, applied_self_signed);
        d.inbounds[idx] = incoming.clone();
        Ok((prev, incoming))
    }) {
        Ok(pair) => pair,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, &e),
    };

    let (check, reload_res) = state.core.apply_and_reload().await;
    let snap = state.store.snapshot();
    let firewall = if snap.settings.auto_manage_firewall {
        sync_inbound_firewall(Some(&previous), Some(&updated), &snap.inbounds)
    } else {
        FirewallActionResult::default()
    };
    Json(serde_json::json!({
        "inbound": updated,
        "reloaded": reload_res.is_ok(),
        "reloadError": reload_res.err().unwrap_or_default(),
        "check": check,
        "firewall": firewall,
    }))
    .into_response()
}

async fn delete_inbound(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    let removed = match state.store.update(|d| {
        let Some(idx) = d.inbounds.iter().position(|i| i.id == id) else {
            return Err("inbound not found".into());
        };
        Ok(d.inbounds.remove(idx))
    }) {
        Ok(item) => item,
        Err(e) => return err_json(StatusCode::NOT_FOUND, &e),
    };

    let (check, reload_res) = state.core.apply_and_reload().await;
    let snap = state.store.snapshot();
    let firewall = if snap.settings.auto_manage_firewall {
        sync_inbound_firewall(Some(&removed), None, &snap.inbounds)
    } else {
        FirewallActionResult::default()
    };
    Json(serde_json::json!({
        "ok": true,
        "reloaded": reload_res.is_ok(),
        "reloadError": reload_res.err().unwrap_or_default(),
        "check": check,
        "firewall": firewall,
    }))
    .into_response()
}

async fn toggle_inbound(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    let (previous, toggled) = match state.store.update(|d| {
        let Some(slot) = d.inbounds.iter_mut().find(|i| i.id == id) else {
            return Err("inbound not found".into());
        };
        let prev = slot.clone();
        slot.enabled = !slot.enabled;
        slot.updated_at = Utc::now();
        Ok((prev, slot.clone()))
    }) {
        Ok(pair) => pair,
        Err(e) => return err_json(StatusCode::NOT_FOUND, &e),
    };

    let (check, reload_res) = state.core.apply_and_reload().await;
    let snap = state.store.snapshot();
    let firewall = if snap.settings.auto_manage_firewall {
        sync_inbound_firewall(Some(&previous), Some(&toggled), &snap.inbounds)
    } else {
        FirewallActionResult::default()
    };
    Json(serde_json::json!({
        "inbound": toggled,
        "reloaded": reload_res.is_ok(),
        "reloadError": reload_res.err().unwrap_or_default(),
        "check": check,
        "firewall": firewall,
    }))
    .into_response()
}

async fn export_inbound(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let snap = state.store.snapshot();
    let Some(inb) = snap.inbounds.iter().find(|i| i.id == id) else {
        return err_json(StatusCode::NOT_FOUND, "inbound not found");
    };
    let fallback_host = extract_request_host(&headers);
    let host = if snap.settings.public_host.trim().is_empty() {
        fallback_host
    } else {
        snap.settings.public_host.clone()
    };
    let hostname = crate::sysinfo::detect_hostname();
    let exports = export_inbound_clients(inb, &host, &hostname);
    Json(serde_json::json!({ "exports": exports })).into_response()
}

async fn gen_reality() -> impl IntoResponse {
    Json(generate_reality_keypair())
}

async fn gen_uuid() -> impl IntoResponse {
    Json(serde_json::json!({ "uuid": generate_uuid() }))
}

#[derive(Deserialize, Default)]
struct GenPassReq {
    #[serde(default)]
    cipher: String,
    #[serde(default)]
    length: usize,
}

async fn gen_password(Json(req): Json<GenPassReq>) -> impl IntoResponse {
    let password = if req.cipher.starts_with("2022-") {
        generate_ss2022_key(&req.cipher)
    } else {
        let len = if req.length == 0 {
            24
        } else {
            req.length.clamp(8, 64)
        };
        generate_random_secret(len)
    };
    Json(serde_json::json!({ "password": password }))
}

async fn list_certs(State(state): State<AppState>) -> impl IntoResponse {
    let snap = state.store.snapshot();
    Json(serde_json::json!({
        "certs": state.certs.list(),
        "acmeAvailable": state.certs.acme_sh_available().is_some(),
        "appliedCertDomain": snap.settings.applied_cert_domain,
        "appliedDomain": snap.settings.applied_domain,
    }))
}

#[derive(Deserialize, Default)]
struct ApplyCertReq {
    #[serde(default)]
    prefix: String,
    /// Also switch panel HTTPS to this cert (default true; ignored in
    /// reverse-proxy/off mode where panel stays plain HTTP).
    #[serde(default = "default_true")]
    panel: bool,
}

fn default_true() -> bool {
    true
}

async fn apply_cert(
    State(state): State<AppState>,
    Path(domain): Path<String>,
    Json(req): Json<ApplyCertReq>,
) -> Response {
    let cert = match state.certs.get(&domain) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::NOT_FOUND, &e),
    };
    let target_domain = match resolve_apply_domain(&cert, &req.prefix) {
        Ok(d) => d,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, &e),
    };
    let is_self_signed = cert.info.as_ref().is_some_and(|i| i.is_self_signed);

    let cert_key = cert.meta.storage_key().to_string();
    let want_panel = req.panel && state.panel_tls_effective_mode != "off";
    let (settings, updated_inbounds) = match state.store.update(|d| {
        if want_panel {
            d.settings.panel_tls_mode = "cert".to_string();
            d.settings.panel_tls_domain = cert_key.clone();
        }
        d.settings.applied_cert_domain = cert_key.clone();
        d.settings.applied_domain = target_domain.clone();
        d.settings.public_host = target_domain.clone();

        let mut count = 0usize;
        let now = Utc::now();
        for inb in &mut d.inbounds {
            if apply_cert_fields_to_inbound(
                inb,
                &cert_key,
                &target_domain,
                is_self_signed,
            ) {
                inb.updated_at = now;
                count += 1;
            }
        }
        Ok((d.settings.clone(), count))
    }) {
        Ok(r) => r,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, &e),
    };

    let mut panel_switched = false;
    let mut panel_switch_error = String::new();
    if want_panel {
        if let Some(tls) = &state.panel_tls_config {
            let dir = state.cfg.certs_dir.join(&cert_key);
            let (cp, kp) = (dir.join("fullchain.pem"), dir.join("privkey.pem"));
            match tls.reload_from_pem_file(&cp, &kp).await {
                Ok(()) => {
                    *state.panel_tls_paths.lock().unwrap() = Some((cp, kp));
                    panel_switched = true;
                }
                Err(e) => {
                    panel_switch_error = e.to_string();
                }
            }
        }
    }
    let live_paths = state.panel_tls_paths.lock().unwrap().clone();
    let panel_effective_mode = live_panel_tls_mode(
        &state.cfg,
        &state.panel_tls_effective_mode,
        state.panel_tls_config.is_some(),
        live_paths.as_ref(),
    );
    let (check, reload_res) = state.core.apply_and_reload().await;
    Json(serde_json::json!({
        "ok": true,
        "panelSwitched": panel_switched,
        "panelSwitchError": panel_switch_error,
        "panelEffectiveMode": panel_effective_mode,
        "appliedCertDomain": settings.applied_cert_domain,
        "appliedDomain": settings.applied_domain,
        "updatedInbounds": updated_inbounds,
        "reloaded": reload_res.is_ok(),
        "reloadError": reload_res.err().unwrap_or_default(),
        "check": check,
    }))
    .into_response()
}

async fn unapply_cert(State(state): State<AppState>) -> Response {
    match state.store.update(|d| {
        d.settings.applied_cert_domain.clear();
        d.settings.applied_domain.clear();
        Ok(())
    }) {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
}

async fn issue_acme_cert(
    State(state): State<AppState>,
    Json(req): Json<IssueAcmeRequest>,
) -> Response {
    match state.certs.issue_acme(req).await {
        Ok(view) => Json(serde_json::json!({ "cert": view })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn link_local_cert(
    State(state): State<AppState>,
    Json(req): Json<LocalSyncCertRequest>,
) -> Response {
    match state.certs.link_local_cert(req) {
        Ok(view) => Json(serde_json::json!({ "cert": view })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn upload_manual_cert(
    State(state): State<AppState>,
    Json(req): Json<UploadCertRequest>,
) -> Response {
    match state.certs.save_manual(req) {
        Ok(view) => Json(serde_json::json!({ "cert": view })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn create_self_signed_cert(
    State(state): State<AppState>,
    Json(req): Json<SelfSignedRequest>,
) -> Response {
    match state.certs.create_self_signed(req) {
        Ok(view) => Json(serde_json::json!({ "cert": view })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn renew_cert(
    State(state): State<AppState>,
    Path(domain): Path<String>,
) -> Response {
    match state.certs.renew(&domain).await {
        Ok(view) => Json(serde_json::json!({ "cert": view })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn delete_cert(
    State(state): State<AppState>,
    Path(domain): Path<String>,
) -> Response {
    match state.certs.delete(&domain) {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn get_metrics() -> impl IntoResponse {
    Json(collect_metrics())
}

async fn apply_bbr() -> Response {
    match apply_bbr_and_quic_tuning() {
        Ok(tuning) => Json(serde_json::json!({ "ok": true, "tuning": tuning })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn disable_bbr() -> Response {
    match disable_bbr_and_quic_tuning() {
        Ok(tuning) => Json(serde_json::json!({ "ok": true, "tuning": tuning })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn get_firewall(State(state): State<AppState>) -> impl IntoResponse {
    let snap = state.store.snapshot();
    Json(build_firewall_guide(
        &snap.inbounds,
        state.cfg.web_port,
        &state.cfg.bind_host,
    ))
}

async fn apply_port_hopping(State(state): State<AppState>) -> Response {
    let snap = state.store.snapshot();
    match apply_port_hopping_rules(&snap.inbounds) {
        Ok(applied) => Json(serde_json::json!({ "ok": true, "applied": applied })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}


#[derive(Deserialize, Default)]
struct PanelTlsReq {
    #[serde(default)]
    mode: String,
    #[serde(default)]
    domain: String,
}

pub fn detect_public_ipv4() -> Option<String> {
    if let Ok(v) = std::env::var("CONCORD_PUBLIC_IP") {
        if !v.trim().is_empty() {
            return Some(v.trim().to_string());
        }
    }
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    sock.local_addr().ok().map(|a| a.ip().to_string())
}

pub fn ensure_panel_self_signed_cert(
    cfg: &AppConfig,
    domain: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let dir = cfg.state_dir.join("panel-tls");
    let cert_path = dir.join("cert.pem");
    let key_path = dir.join("key.pem");
    if !cert_path.is_file() || !key_path.is_file() {
        let domain = if domain.trim().is_empty() {
            "localhost".to_string()
        } else {
            domain.trim().to_string()
        };
        let mut extra_sans = vec!["localhost".to_string()];
        if let Some(ip) = detect_public_ipv4() {
            extra_sans.push(ip);
        }
        let (cert_pem, key_pem) =
            crate::crypto::generate_self_signed_cert_with_sans(&domain, &extra_sans)?;
        std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(&cert_path, cert_pem))
            .and_then(|_| std::fs::write(&key_path, key_pem))
            .map_err(|e| format!("persist panel TLS cert: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
        }
    }
    Ok((cert_path, key_path))
}

fn live_panel_tls_mode(
    cfg: &AppConfig,
    startup_mode: &str,
    tls_active: bool,
    paths: Option<&(std::path::PathBuf, std::path::PathBuf)>,
) -> String {
    if !tls_active || startup_mode == "off" {
        return "off".to_string();
    }
    if let Some((cp, _)) = paths {
        if cp.starts_with(cfg.state_dir.join("panel-tls")) {
            return "self-signed".to_string();
        }
        if cp.starts_with(&cfg.certs_dir) {
            return "cert".to_string();
        }
        if cfg.panel_tls_cert.as_ref().is_some_and(|p| p == cp) {
            return "file".to_string();
        }
    }
    startup_mode.to_string()
}

async fn get_panel_tls(State(state): State<AppState>) -> impl IntoResponse {
    let snap = state.store.snapshot();
    let paths = state.panel_tls_paths.lock().unwrap().clone();
    let cert_info = paths.as_ref().and_then(|(cp, _)| {
        std::fs::read(cp)
            .ok()
            .and_then(|b| crate::crypto::inspect_cert_pem(&b).ok())
    });
    let effective_mode = live_panel_tls_mode(
        &state.cfg,
        &state.panel_tls_effective_mode,
        state.panel_tls_config.is_some(),
        paths.as_ref(),
    );
    Json(serde_json::json!({
        "effectiveMode": effective_mode,
        "settingMode": snap.settings.panel_tls_mode,
        "settingDomain": snap.settings.panel_tls_domain,
        "envExplicit": state.cfg.panel_tls_env_explicit,
        "appliedCertDomain": snap.settings.applied_cert_domain,
        "appliedDomain": snap.settings.applied_domain,
        "basePath": state.cfg.base_path,
        "webPort": state.cfg.web_port,
        "detectedIpv4": detect_public_ipv4().unwrap_or_default(),
        "cert": cert_info,
    }))
}

async fn update_panel_tls(
    State(state): State<AppState>,
    Json(req): Json<PanelTlsReq>,
) -> Response {
    let mode = req.mode.trim().to_ascii_lowercase();
    if !["", "self-signed", "cert", "off"].contains(&mode.as_str()) {
        return err_json(StatusCode::BAD_REQUEST, "mode must be '', self-signed, cert or off");
    }
    if mode == "cert" && req.domain.trim().is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "cert mode requires domain");
    }
    let resolved_cert_key = if mode == "cert" {
        match state.certs.get(&req.domain) {
            Ok(v) => v.meta.storage_key().to_string(),
            Err(e) => return err_json(StatusCode::NOT_FOUND, &e),
        }
    } else {
        String::new()
    };
    let applied_cert_domain = match state.store.update(|d| {
        d.settings.panel_tls_mode = mode.clone();
        d.settings.panel_tls_domain = resolved_cert_key.clone();
        Ok(d.settings.applied_cert_domain.clone())
    }) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, &e),
    };
    // Hot-switch whenever both source and target are HTTPS so switching
    // between formal certs, auto, and self-signed takes effect immediately.
    let mut switched = false;
    let mut needs_restart = false;
    if mode == "off" {
        if state.panel_tls_config.is_some() {
            needs_restart = true;
        }
    } else if let Some(tls) = &state.panel_tls_config {
        let target_paths = match mode.as_str() {
            "cert" => {
                let dir = state.cfg.certs_dir.join(&resolved_cert_key);
                Ok((dir.join("fullchain.pem"), dir.join("privkey.pem")))
            }
            "self-signed" => {
                ensure_panel_self_signed_cert(&state.cfg, &state.cfg.panel_tls_domain)
            }
            _ => {
                // "" = auto: use applied cert if files exist, otherwise self-signed
                if !applied_cert_domain.is_empty() {
                    let dir = state.cfg.certs_dir.join(&applied_cert_domain);
                    let (cp, kp) = (dir.join("fullchain.pem"), dir.join("privkey.pem"));
                    if cp.is_file() && kp.is_file() {
                        Ok((cp, kp))
                    } else {
                        ensure_panel_self_signed_cert(&state.cfg, &state.cfg.panel_tls_domain)
                    }
                } else {
                    ensure_panel_self_signed_cert(&state.cfg, &state.cfg.panel_tls_domain)
                }
            }
        };
        match target_paths {
            Ok((cp, kp)) => match tls.reload_from_pem_file(&cp, &kp).await {
                Ok(()) => {
                    *state.panel_tls_paths.lock().unwrap() = Some((cp, kp));
                    switched = true;
                }
                Err(e) => {
                    return err_json(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &format!("failed to reload panel TLS cert: {e}"),
                    );
                }
            },
            Err(e) => {
                return err_json(StatusCode::INTERNAL_SERVER_ERROR, &e);
            }
        }
    } else {
        needs_restart = true;
    }
    let live_paths = state.panel_tls_paths.lock().unwrap().clone();
    let effective_mode = live_panel_tls_mode(
        &state.cfg,
        &state.panel_tls_effective_mode,
        state.panel_tls_config.is_some(),
        live_paths.as_ref(),
    );
    Json(serde_json::json!({
        "ok": true,
        "mode": mode,
        "effectiveMode": effective_mode,
        "switched": switched,
        "needsRestart": needs_restart,
        "envExplicit": state.cfg.panel_tls_env_explicit,
    }))
    .into_response()
}

async fn get_settings(State(state): State<AppState>) -> impl IntoResponse {
    let snap = state.store.snapshot();
    Json(serde_json::json!({
        "settings": snap.settings,
        "basePath": state.cfg.base_path,
        "bindHost": state.cfg.bind_host,
        "webPort": state.cfg.web_port,
        "fromEnv": state.auth.from_env(),
    }))
}

async fn update_settings(
    State(state): State<AppState>,
    Json(incoming): Json<ServerSettings>,
) -> Response {
    let saved = match state.store.update(|d| {
        let mut next = incoming;
        if next.sub_token.trim().is_empty() {
            next.sub_token = d.settings.sub_token.clone();
        }
        // Keep applied certificate domain locked until explicitly unapplied on the Certs page
        next.applied_cert_domain = d.settings.applied_cert_domain.clone();
        next.applied_domain = d.settings.applied_domain.clone();
        if !d.settings.applied_domain.is_empty() {
            next.public_host = d.settings.applied_domain.clone();
        }
        d.settings = next.clone();
        Ok(next)
    }) {
        Ok(s) => s,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, &e),
    };

    let (check, reload_res) = state.core.apply_and_reload().await;
    Json(serde_json::json!({
        "settings": saved,
        "reloaded": reload_res.is_ok(),
        "reloadError": reload_res.err().unwrap_or_default(),
        "check": check,
    }))
    .into_response()
}

async fn rotate_sub_token(State(state): State<AppState>) -> Response {
    match state.store.update(|d| {
        d.settings.sub_token = generate_random_secret(28);
        Ok(d.settings.sub_token.clone())
    }) {
        Ok(token) => Json(serde_json::json!({ "subToken": token })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
}

async fn reset_traffic(State(state): State<AppState>) -> Response {
    match state.store.reset_traffic() {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
}

async fn get_core_status(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.core.status())
}

async fn check_core_update(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let cur = state.core.status().concord_version;
    let proxy = q.get("proxy").map(String::as_str).unwrap_or("");
    let mirror = q.get("mirror").map(String::as_str).unwrap_or("");
    match check_upstream_update(&state.cfg, &cur, proxy, mirror).await {
        Ok(info) => Json(info).into_response(),
        Err(e) => err_json(StatusCode::BAD_GATEWAY, &e),
    }
}

async fn handle_core_upgrade(
    State(state): State<AppState>,
    Json(req): Json<CoreUpgradeRequest>,
) -> Response {
    match upgrade_core(&state.core, &state.cfg, req).await {
        Ok(res) => Json(res).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn handle_panel_update_check(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let proxy = q.get("proxy").map(String::as_str).unwrap_or("");
    let mirror = q.get("mirror").map(String::as_str).unwrap_or("");
    match check_panel_update(&state.cfg, proxy, mirror).await {
        Ok(info) => Json(info).into_response(),
        Err(e) => err_json(StatusCode::BAD_GATEWAY, &e),
    }
}

async fn handle_panel_upgrade(
    State(state): State<AppState>,
    Json(req): Json<CoreUpgradeRequest>,
) -> Response {
    match upgrade_panel(&state.cfg, req).await {
        Ok(res) => Json(res).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, &e),
    }
}

async fn reload_core(State(state): State<AppState>) -> impl IntoResponse {
    let (check, res) = state.core.apply_and_reload().await;
    Json(serde_json::json!({
        "ok": res.is_ok(),
        "error": res.err().unwrap_or_default(),
        "check": check,
        "status": state.core.status(),
    }))
}

async fn restart_core(State(state): State<AppState>) -> impl IntoResponse {
    let (check, res) = state.core.restart().await;
    Json(serde_json::json!({
        "ok": res.is_ok(),
        "error": res.err().unwrap_or_default(),
        "check": check,
        "status": state.core.status(),
    }))
}

async fn get_core_config(State(state): State<AppState>) -> impl IntoResponse {
    Json(serde_json::json!({
        "yaml": state.core.active_config_yaml(),
    }))
}

async fn get_core_logs(State(state): State<AppState>) -> impl IntoResponse {
    Json(serde_json::json!({
        "lines": state.core.logs(),
    }))
}

async fn get_connections(State(state): State<AppState>) -> Response {
    proxy::proxy_core_get(&state.core, "/connections").await
}

async fn close_connection(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    proxy::proxy_core_delete(&state.core, &format!("/connections/{id}")).await
}

async fn close_all_connections(State(state): State<AppState>) -> Response {
    proxy::proxy_core_delete(&state.core, "/connections").await
}

async fn ws_traffic(State(state): State<AppState>, ws: WebSocketUpgrade) -> Response {
    let addr = state.core.core_addr().to_string();
    let secret = state.core.internal_secret().to_string();
    ws.on_upgrade(move |socket| proxy::bridge_ws(socket, addr, secret, "/traffic".into()))
}

async fn ws_logs(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
    ws: WebSocketUpgrade,
) -> Response {
    let level = q.get("level").cloned().unwrap_or_else(|| "info".into());
    let addr = state.core.core_addr().to_string();
    let secret = state.core.internal_secret().to_string();
    ws.on_upgrade(move |socket| {
        proxy::bridge_ws(socket, addr, secret, format!("/logs?level={level}"))
    })
}

async fn download_backup(State(state): State<AppState>) -> Response {
    let snap = state.store.snapshot();
    match serde_json::to_vec_pretty(&snap) {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/json"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"concord-server-backup.json\"",
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn restore_backup(
    State(state): State<AppState>,
    Json(incoming): Json<StoreData>,
) -> Response {
    if let Err(e) = state.store.restore(incoming) {
        return err_json(StatusCode::BAD_REQUEST, &e);
    }
    let (check, reload_res) = state.core.apply_and_reload().await;
    Json(serde_json::json!({
        "ok": true,
        "reloaded": reload_res.is_ok(),
        "reloadError": reload_res.err().unwrap_or_default(),
        "check": check,
    }))
    .into_response()
}

async fn serve_subscription(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let snap = state.store.snapshot();
    if !snap.settings.sub_enabled || snap.settings.sub_token != token {
        return StatusCode::NOT_FOUND.into_response();
    }
    let fallback_host = extract_request_host(&headers);
    let format = q
        .get("format")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "clash".into());

    let userinfo = format!(
        "upload={}; download={}; total=0; expire=0",
        snap.traffic.upload_bytes, snap.traffic.download_bytes
    );

    let hostname = crate::sysinfo::detect_hostname();
    if format == "uri" || format == "base64" {
        let body = build_base64_uri_subscription(&snap, &fallback_host, &hostname);
        return (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (
                    header::HeaderName::from_static("subscription-userinfo"),
                    userinfo.as_str(),
                ),
            ],
            body,
        )
            .into_response();
    }

    let yaml = build_clash_subscription(&snap, &fallback_host, &hostname);
    let fname = snap
        .settings
        .server_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect::<String>();
    let disp = format!(
        "attachment; filename=\"{}.yaml\"",
        if fname.is_empty() { "concord" } else { &fname }
    );
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/yaml; charset=utf-8"),
            (header::CONTENT_DISPOSITION, disp.as_str()),
            (
                header::HeaderName::from_static("subscription-userinfo"),
                userinfo.as_str(),
            ),
        ],
        yaml,
    )
        .into_response()
}

fn normalize_and_validate_inbound(inb: &mut Inbound) -> Result<(), String> {
    inb.name = inb.name.trim().to_string();
    if inb.name.is_empty() {
        return Err("inbound name is required".into());
    }
    inb.port = inb.port.trim().to_string();
    if inb.port.is_empty() {
        return Err("inbound port is required".into());
    }
    if inb.listen.trim().is_empty() {
        inb.listen = if inb.ip_family == "ipv6" {
            "::".into()
        } else {
            "0.0.0.0".into()
        };
    }
    if inb.ip_family.trim().is_empty() {
        inb.ip_family = if inb.listen.contains(':') {
            "ipv6".into()
        } else {
            "ipv4".into()
        };
    }
    // Derive Reality public key automatically if private key is set but public key is missing
    if let Some(ref mut r) = inb.reality {
        if r.enabled && !r.private_key.trim().is_empty() && r.public_key.trim().is_empty() {
            r.public_key = derive_reality_public_key(&r.private_key)?;
        }
    }
    Ok(())
}

fn inbound_needs_tls_cert(inb: &Inbound) -> bool {
    if inb.reality.as_ref().is_some_and(|r| r.enabled) {
        return false;
    }
    match inb.protocol {
        ProtocolType::Hysteria2
        | ProtocolType::Tuic
        | ProtocolType::Anytls
        | ProtocolType::Naive => true,
        ProtocolType::Trojan | ProtocolType::Vless | ProtocolType::Vmess => inb.tls_enabled,
        ProtocolType::Shadowsocks => false,
    }
}

fn apply_cert_fields_to_inbound(
    inb: &mut Inbound,
    cert_key: &str,
    applied_domain: &str,
    is_self_signed: bool,
) -> bool {
    let mut changed = false;
    // Keep IPv6-only node's explicit IPv6 address intact; for normal nodes clear per-node host override
    // so share links inherit the locked global appliedDomain.
    if inb.ip_family != "ipv6" && !inb.public_host.is_empty() {
        inb.public_host.clear();
        changed = true;
    }
    if inbound_needs_tls_cert(inb)
        && (inb.tls_domain != cert_key
            || inb.tls_sni != applied_domain
            || !inb.tls_enabled
            || inb.skip_cert_verify != is_self_signed)
    {
        inb.tls_enabled = true;
        inb.tls_domain = cert_key.to_string();
        inb.tls_sni = applied_domain.to_string();
        inb.skip_cert_verify = is_self_signed;
        changed = true;
    }
    changed
}

fn enforce_applied_cert_on_inbound(
    inb: &mut Inbound,
    settings: &ServerSettings,
    is_self_signed: bool,
) {
    if settings.applied_domain.is_empty() || settings.applied_cert_domain.is_empty() {
        return;
    }
    apply_cert_fields_to_inbound(
        inb,
        &settings.applied_cert_domain,
        &settings.applied_domain,
        is_self_signed,
    );
}

fn unique_inbound_name(existing: &[Inbound], base: &str) -> String {
    if !existing.iter().any(|i| i.name == base) {
        return base.to_string();
    }
    for idx in 2..1000 {
        let cand = format!("{base}-{idx}");
        if !existing.iter().any(|i| i.name == cand) {
            return cand;
        }
    }
    format!("{base}-{}", new_id())
}

fn pick_next_free_port(existing: &[Inbound], base_port_str: &str) -> String {
    let base = base_port_str
        .split([',', '-', '/'])
        .next()
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(20443);
    let mut candidate = if base >= 65500 { 20000 } else { base + 1 };
    for _ in 0..5000 {
        let s = candidate.to_string();
        if !existing.iter().any(|i| i.port.trim() == s) {
            return s;
        }
        candidate = if candidate >= 65500 {
            20000
        } else {
            candidate + 1
        };
    }
    (base.saturating_add(1)).to_string()
}

fn merge_firewall_results(dst: &mut FirewallActionResult, src: FirewallActionResult) {
    dst.managed = dst.managed || src.managed;
    if dst.backend.is_empty() {
        dst.backend = src.backend;
    }
    for p in src.opened {
        if !dst.opened.contains(&p) {
            dst.opened.push(p);
        }
    }
    for p in src.closed {
        if !dst.closed.contains(&p) {
            dst.closed.push(p);
        }
    }
    for w in src.warnings {
        if !dst.warnings.contains(&w) {
            dst.warnings.push(w);
        }
    }
    dst.cloud_hint = dst.cloud_hint || src.cloud_hint;
}

fn extract_request_host(headers: &HeaderMap) -> String {
    headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|h| {
            if let Some(stripped) = h.strip_prefix('[') {
                stripped.split(']').next().unwrap_or(h).to_string()
            } else {
                h.split(':').next().unwrap_or(h).to_string()
            }
        })
        .unwrap_or_default()
}

fn err_json(status: StatusCode, msg: &str) -> Response {
    (status, Json(serde_json::json!({ "error": msg }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_live_panel_tls_mode_tracks_hot_switched_paths() {
        let mut cfg = AppConfig::load_from_env("test");
        cfg.state_dir = std::path::PathBuf::from("/tmp/concord-test/state");
        cfg.certs_dir = std::path::PathBuf::from("/tmp/concord-test/certs");
        cfg.panel_tls_cert = Some(std::path::PathBuf::from("/etc/ssl/custom/fullchain.pem"));

        let self_pair = (
            cfg.state_dir.join("panel-tls/cert.pem"),
            cfg.state_dir.join("panel-tls/key.pem"),
        );
        let cert_pair = (
            cfg.certs_dir.join("023119.xyz/fullchain.pem"),
            cfg.certs_dir.join("023119.xyz/privkey.pem"),
        );
        let file_pair = (
            std::path::PathBuf::from("/etc/ssl/custom/fullchain.pem"),
            std::path::PathBuf::from("/etc/ssl/custom/privkey.pem"),
        );

        assert_eq!(
            live_panel_tls_mode(&cfg, "self-signed", true, Some(&cert_pair)),
            "cert"
        );
        assert_eq!(
            live_panel_tls_mode(&cfg, "cert", true, Some(&self_pair)),
            "self-signed"
        );
        assert_eq!(
            live_panel_tls_mode(&cfg, "self-signed", true, Some(&file_pair)),
            "file"
        );
        assert_eq!(live_panel_tls_mode(&cfg, "off", false, None), "off");
        assert_eq!(
            live_panel_tls_mode(&cfg, "self-signed", false, Some(&cert_pair)),
            "off"
        );
    }
}
