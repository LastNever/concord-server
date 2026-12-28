pub mod proxy;
pub mod spa;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, Request, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;

use crate::auth::{generate_random_secret, AuthManager};
use crate::certs::{
    CertManager, IssueAcmeRequest, LocalSyncCertRequest, SelfSignedRequest, UploadCertRequest,
};
use crate::config::AppConfig;
use crate::core::CoreManager;
use crate::crypto::{
    derive_reality_public_key, generate_reality_keypair, generate_ss2022_key, generate_uuid,
};
use crate::store::{new_id, Inbound, ServerSettings, Store, StoreData};
use crate::synth::{
    build_base64_uri_subscription, build_clash_subscription, export_inbound_clients,
};
use crate::sysinfo::{
    apply_bbr_and_quic_tuning, apply_port_hopping_rules, build_firewall_guide, collect_metrics,
    sync_inbound_firewall, FirewallActionResult,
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
        .route("/api/certs/{domain}/renew", post(renew_cert))
        .route("/api/certs/{domain}", delete(delete_cert))
        .route("/api/system/metrics", get(get_metrics))
        .route("/api/system/bbr", post(apply_bbr))
        .route("/api/system/firewall", get(get_firewall))
        .route("/api/system/port-hopping", post(apply_port_hopping))
        .route("/api/settings", get(get_settings).put(update_settings))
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
    let is_https = headers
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
    }))
}

async fn list_inbounds(State(state): State<AppState>) -> impl IntoResponse {
    let snap = state.store.snapshot();
    Json(serde_json::json!({
        "inbounds": snap.inbounds,
        "publicHost": snap.settings.public_host,
    }))
}

async fn create_inbound(
    State(state): State<AppState>,
    Json(mut incoming): Json<Inbound>,
) -> Response {
    if let Err(e) = normalize_and_validate_inbound(&mut incoming) {
        return err_json(StatusCode::BAD_REQUEST, &e);
    }
    let now = Utc::now();
    incoming.id = new_id();
    incoming.created_at = now;
    incoming.updated_at = now;

    let created = match state.store.update(|d| {
        if d.inbounds.iter().any(|i| i.name == incoming.name) {
            return Err(format!("inbound name '{}' already exists", incoming.name));
        }
        d.inbounds.push(incoming.clone());
        Ok(incoming)
    }) {
        Ok(i) => i,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, &e),
    };

    let (check, reload_res) = state.core.apply_and_reload().await;
    let snap = state.store.snapshot();
    let firewall = if snap.settings.auto_manage_firewall {
        sync_inbound_firewall(None, Some(&created), &snap.inbounds)
    } else {
        FirewallActionResult::default()
    };
    Json(serde_json::json!({
        "inbound": created,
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
    let (previous, updated) = match state.store.update(|d| {
        if d.inbounds
            .iter()
            .any(|i| i.id != id && i.name == incoming.name)
        {
            return Err(format!("inbound name '{}' already exists", incoming.name));
        }
        let Some(slot) = d.inbounds.iter_mut().find(|i| i.id == id) else {
            return Err("inbound not found".into());
        };
        let prev = slot.clone();
        incoming.id = slot.id.clone();
        incoming.created_at = slot.created_at;
        incoming.updated_at = Utc::now();
        *slot = incoming.clone();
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
    let exports = export_inbound_clients(inb, &host);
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
    Json(serde_json::json!({
        "certs": state.certs.list(),
        "acmeAvailable": state.certs.acme_sh_available().is_some(),
    }))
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

    if format == "uri" || format == "base64" {
        let body = build_base64_uri_subscription(&snap, &fallback_host);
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

    let yaml = build_clash_subscription(&snap, &fallback_host);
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
        inb.listen = "0.0.0.0".into();
    }
    // Derive Reality public key automatically if private key is set but public key is missing
    if let Some(ref mut r) = inb.reality {
        if r.enabled && !r.private_key.trim().is_empty() && r.public_key.trim().is_empty() {
            r.public_key = derive_reality_public_key(&r.private_key)?;
        }
    }
    Ok(())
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
