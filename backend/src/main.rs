use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use concord_serverd::auth::AuthManager;
use concord_serverd::certs::CertManager;
use concord_serverd::config::AppConfig;
use concord_serverd::core::CoreManager;
use concord_serverd::server::{build_plain_http_fallback_router, build_router, AppState};
use concord_serverd::store::Store;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tracing::{error, info, warn};

const APP_VERSION: &str = match option_env!("APP_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => concat!("v", env!("CARGO_PKG_VERSION")),
};

fn main() {
    tracing_subscriber::fmt()
        .with_target(false)
        .with_level(true)
        .init();

    let cfg = AppConfig::load_from_env(APP_VERSION);

    // Lean Tokio runtime (default 2 workers) to keep idle RSS ultra-low on 512MB VPSes
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(cfg.worker_threads)
        .enable_all()
        .build()
        .expect("failed to build tokio runtime");

    rt.block_on(async_main(cfg));
}

/// Resolve panel TLS cert/key PEM paths, generating+persisting a self-signed
/// pair on first use. Returns None for plain HTTP mode.
fn detect_public_ip() -> Option<String> {
    if let Ok(v) = std::env::var("CONCORD_PUBLIC_IP") {
        if !v.trim().is_empty() {
            return Some(v.trim().to_string());
        }
    }
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    sock.local_addr().ok().map(|a| a.ip().to_string())
}

fn panel_tls_paths(
    cfg: &AppConfig,
    mode: &str,
    domain: &str,
) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    match mode {
        "cert" => {
            if domain.is_empty() {
                error!("panel TLS cert mode requires a cert domain");
                std::process::exit(1);
            }
            let dir = cfg.certs_dir.join(domain);
            Some((dir.join("fullchain.pem"), dir.join("privkey.pem")))
        }
        "file" => match (&cfg.panel_tls_cert, &cfg.panel_tls_key) {
            (Some(c), Some(k)) => Some((c.clone(), k.clone())),
            _ => {
                error!("CONCORD_PANEL_TLS=file requires CONCORD_PANEL_TLS_CERT and CONCORD_PANEL_TLS_KEY");
                std::process::exit(1);
            }
        },
        "self-signed" => {
            let dir = cfg.state_dir.join("panel-tls");
            let cert_path = dir.join("cert.pem");
            let key_path = dir.join("key.pem");
            if !cert_path.is_file() || !key_path.is_file() {
                let domain = if domain.is_empty() {
                    "localhost".to_string()
                } else {
                    domain.to_string()
                };
                let mut extra_sans = vec!["localhost".to_string()];
                if let Some(ip) = detect_public_ip() {
                    extra_sans.push(ip);
                }
                let (cert_pem, key_pem) = match concord_serverd::crypto::generate_self_signed_cert_with_sans(
                    &domain,
                    &extra_sans,
                ) {
                        Ok(v) => v,
                        Err(e) => {
                            error!("failed to generate panel self-signed cert: {e}");
                            std::process::exit(1);
                        }
                    };
                if let Err(e) = std::fs::create_dir_all(&dir)
                    .and_then(|_| std::fs::write(&cert_path, cert_pem))
                    .and_then(|_| std::fs::write(&key_path, key_pem))
                {
                    error!("failed to persist panel TLS cert: {e}");
                    std::process::exit(1);
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(
                        &key_path,
                        std::fs::Permissions::from_mode(0o600),
                    );
                }
                info!("Generated panel self-signed TLS cert for {domain} in {}", dir.display());
            }
            Some((cert_path, key_path))
        }
        _ => None,
    }
}

async fn async_main(cfg: AppConfig) {
    // Upgrade guard: pre-v0.5 installs without explicit panel TLS env were
    // plain HTTP (often behind a reverse proxy). Preserve that instead of
    // silently switching to self-signed HTTPS on binary auto-update.
    let pre_existing_store = cfg.state_dir.join("store.json").exists()
        && !std::fs::read_to_string(cfg.state_dir.join("store.json"))
            .map(|raw| raw.contains("panelTlsMode"))
            .unwrap_or(false);
    let store = match Store::new(cfg.state_dir.clone()) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            error!("failed to initialize state store: {e}");
            std::process::exit(1);
        }
    };

    let auth = match AuthManager::new(
        cfg.state_dir.clone(),
        cfg.web_secret.clone(),
        cfg.no_auth,
    ) {
        Ok(a) => Arc::new(a),
        Err(e) => {
            error!("failed to initialize auth manager: {e}");
            std::process::exit(1);
        }
    };

    if !auth.auth_enabled() {
        warn!("WARNING: CONCORD_NO_AUTH=true — Panel authentication is DISABLED.");
    } else if auth.generated_new() {
        info!("=================================================================");
        info!("  Generated initial Panel Secret: {}", auth.current_secret());
        info!("  Saved to: {}/web_secret", cfg.state_dir.display());
        info!("  Set CONCORD_WEB_SECRET env var to customize.");
        info!("=================================================================");
    } else if auth.from_env() {
        info!("Panel authentication enabled (CONCORD_WEB_SECRET).");
    } else {
        info!(
            "Panel authentication enabled (loaded from {}/web_secret).",
            cfg.state_dir.display()
        );
    }

    let certs = match CertManager::new(cfg.certs_dir.clone(), store.clone()) {
        Ok(c) => Arc::new(c),
        Err(e) => {
            error!("failed to initialize cert manager: {e}");
            std::process::exit(1);
        }
    };
    certs.start_auto_renewer();

    let core = match CoreManager::new(cfg.clone(), store.clone()) {
        Ok(c) => Arc::new(c),
        Err(e) => {
            error!("failed to initialize core manager: {e}");
            std::process::exit(1);
        }
    };

    match tokio::time::timeout(Duration::from_secs(20), core.start()).await {
        Ok((check_res, Err(start_err))) => {
            warn!(
                "Concord core did not start on boot: {start_err} (Panel will still start so you can configure it)"
            );
            if let Some(cr) = check_res {
                if !cr.error.is_empty() {
                    warn!("concord -t output: {}", cr.error);
                }
            }
        }
        Ok((_, Ok(()))) => {
            let st = core.status();
            info!(
                "Concord core started (version={}, pid={}, controller={})",
                st.concord_version, st.pid, cfg.core_addr
            );
        }
        Err(_) => {
            warn!("Concord core start timed out on boot (Panel will still start)");
        }
    }

    core.start_traffic_collector();
    concord_serverd::updater::start_core_auto_updater(core.clone(), cfg.clone(), store.clone());

    // Effective panel TLS: explicit env > Web/CLI store setting > auto
    // (applied cert if any, else self-signed). Install script only seeds
    // the first boot; day-to-day changes happen in Web/CLI.
    let (eff_mode, eff_domain) = if cfg.panel_tls_env_explicit {
        (cfg.panel_tls_mode.clone(), cfg.panel_tls_domain.clone())
    } else {
        let snap = store.snapshot();
        match snap.settings.panel_tls_mode.as_str() {
            "self-signed" | "off" => (snap.settings.panel_tls_mode.clone(), String::new()),
            "cert" => ("cert".to_string(), snap.settings.panel_tls_domain.clone()),
            _ if !snap.settings.applied_cert_domain.is_empty() => {
                ("cert".to_string(), snap.settings.applied_cert_domain.clone())
            }
            _ if pre_existing_store => ("off".to_string(), String::new()),
            _ => ("self-signed".to_string(), cfg.panel_tls_domain.clone()),
        }
    };
    let tls_paths = panel_tls_paths(&cfg, &eff_mode, &eff_domain);
    let panel_tls_paths_shared = Arc::new(std::sync::Mutex::new(tls_paths.clone()));
    let panel_tls_config = match &tls_paths {
        Some((cp, kp)) => {
            let _ = rustls::crypto::ring::default_provider().install_default();
            match axum_server::tls_rustls::RustlsConfig::from_pem_file(cp, kp).await {
                Ok(c) => Some(c),
                Err(e) => {
                    error!("failed to load panel TLS cert/key: {e}");
                    core.close().await;
                    std::process::exit(1);
                }
            }
        }
        None => None,
    };

    let bind_addr = cfg.bind_addr();
    let app_state = AppState {
        cfg: cfg.clone(),
        auth,
        store,
        core: core.clone(),
        certs,
        panel_tls_config: panel_tls_config.clone(),
        panel_tls_paths: panel_tls_paths_shared.clone(),
        panel_tls_effective_mode: eff_mode.clone(),
    };
    let app = build_router(app_state.clone());
    let plain_app = build_plain_http_fallback_router(app_state);

    let scheme = if eff_mode != "off" { "https" } else { "http" };
    info!(
        "Concord Server Panel listening on {scheme}://{}{} (version={}, workers={}, tls={})",
        bind_addr, cfg.base_path, cfg.version, cfg.worker_threads, eff_mode
    );

    let res: std::io::Result<()> = match panel_tls_config {
        Some(tls_config) => {
            // Hot-reload cert/key when files change (ACME renewal, 1Panel
            // local-sync, manual replacement) — no restart, no dropped panel.
            // Paths are read from shared state so Web/CLI cert switches apply.
            {
                let watch_cfg = tls_config.clone();
                let watch_paths = panel_tls_paths_shared.clone();
                tokio::spawn(async move {
                    let stamp = |p: &std::path::Path| {
                        std::fs::metadata(p).and_then(|m| m.modified()).ok()
                    };
                    let mut last: Option<(std::path::PathBuf, std::path::PathBuf)> = None;
                    let mut last_stamp = (None, None);
                    let mut interval = tokio::time::interval(Duration::from_secs(60));
                    interval.tick().await;
                    loop {
                        interval.tick().await;
                        let current = watch_paths.lock().unwrap().clone();
                        if let Some((cp, kp)) = current {
                            let now = (stamp(&cp), stamp(&kp));
                            if last.as_ref() != Some(&(cp.clone(), kp.clone()))
                                || now != last_stamp
                            {
                                match watch_cfg.reload_from_pem_file(&cp, &kp).await {
                                    Ok(()) => {
                                        info!("Panel TLS certificate hot-reloaded from disk");
                                        last = Some((cp, kp));
                                        last_stamp = now;
                                    }
                                    Err(e) => {
                                        warn!("Panel TLS hot-reload failed (keeping old cert): {e}");
                                    }
                                }
                            }
                        }
                    }
                });
            }
            let addr: SocketAddr = match bind_addr.parse() {
                Ok(a) => a,
                Err(e) => {
                    error!("invalid panel bind address {bind_addr}: {e}");
                    core.close().await;
                    std::process::exit(1);
                }
            };
            let acceptor = DualTlsAcceptor {
                tls: axum_server::tls_rustls::RustlsAcceptor::new(tls_config),
                plain_app,
            };
            axum_server::bind(addr)
                .acceptor(acceptor)
                .serve(app.into_make_service())
                .await
        }
        None => {
            let make_service = app.into_make_service_with_connect_info::<SocketAddr>();
            let listener = match TcpListener::bind(&bind_addr).await {
                Ok(l) => l,
                Err(e) => {
                    error!("failed to bind panel HTTP server on {bind_addr}: {e}");
                    core.close().await;
                    std::process::exit(1);
                }
            };
            axum::serve(listener, make_service)
                .with_graceful_shutdown(shutdown_signal())
                .await
        }
    };

    if let Err(e) = res {
        error!("panel server error: {e}");
    }

    core.close().await;
    info!("Concord Server shutdown complete.");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut sigterm) = signal(SignalKind::terminate()) {
            sigterm.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => info!("received SIGINT, shutting down gracefully..."),
        _ = terminate => info!("received SIGTERM, shutting down gracefully..."),
    }
}

type RustlsStream = <axum_server::tls_rustls::RustlsAcceptor as axum_server::accept::Accept<
    TcpStream,
    axum::Router,
>>::Stream;

enum MaybeTlsStream {
    Tls(Box<RustlsStream>),
    Plain(TcpStream),
}

impl AsyncRead for MaybeTlsStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            MaybeTlsStream::Tls(s) => Pin::new(&mut **s).poll_read(cx, buf),
            MaybeTlsStream::Plain(s) => Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for MaybeTlsStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            MaybeTlsStream::Tls(s) => Pin::new(&mut **s).poll_write(cx, buf),
            MaybeTlsStream::Plain(s) => Pin::new(s).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            MaybeTlsStream::Tls(s) => Pin::new(&mut **s).poll_flush(cx),
            MaybeTlsStream::Plain(s) => Pin::new(s).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            MaybeTlsStream::Tls(s) => Pin::new(&mut **s).poll_shutdown(cx),
            MaybeTlsStream::Plain(s) => Pin::new(s).poll_shutdown(cx),
        }
    }
}

/// Same-port TLS + restricted HTTP fallback acceptor:
/// - TLS connections (first byte 0x16) are served normally over HTTPS with live cert hot-reload.
/// - Plain HTTP connections are routed to `plain_app`, which ONLY permits `/sub/{token}` when
///   `subAllowHttp` is explicitly enabled and redirects/rejects everything else to HTTPS.
#[derive(Clone)]
struct DualTlsAcceptor {
    tls: axum_server::tls_rustls::RustlsAcceptor,
    plain_app: axum::Router,
}

impl axum_server::accept::Accept<TcpStream, axum::Router> for DualTlsAcceptor {
    type Stream = MaybeTlsStream;
    type Service = axum::Router;
    type Future = Pin<
        Box<dyn std::future::Future<Output = io::Result<(Self::Stream, Self::Service)>> + Send>,
    >;

    fn accept(&self, stream: TcpStream, service: axum::Router) -> Self::Future {
        let tls = self.tls.clone();
        let plain_app = self.plain_app.clone();
        Box::pin(async move {
            let peer = stream
                .peer_addr()
                .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 0)));
            let mut first = [0u8; 1];
            let n = tokio::time::timeout(Duration::from_secs(5), stream.peek(&mut first))
                .await
                .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "connection peek timeout"))??;
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "empty connection",
                ));
            }
            if first[0] == 0x16 {
                let svc = service.layer(axum::Extension(axum::extract::ConnectInfo(peer)));
                let (tls_stream, svc) = tls.accept(stream, svc).await?;
                Ok((MaybeTlsStream::Tls(Box::new(tls_stream)), svc))
            } else {
                let svc = plain_app.layer(axum::Extension(axum::extract::ConnectInfo(peer)));
                Ok((MaybeTlsStream::Plain(stream), svc))
            }
        })
    }
}
