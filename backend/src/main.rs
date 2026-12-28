use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use concord_serverd::auth::AuthManager;
use concord_serverd::certs::CertManager;
use concord_serverd::config::AppConfig;
use concord_serverd::core::CoreManager;
use concord_serverd::server::{build_router, AppState};
use concord_serverd::store::Store;
use tokio::net::TcpListener;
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

async fn async_main(cfg: AppConfig) {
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

    let bind_addr = cfg.bind_addr();
    let app_state = AppState {
        cfg: cfg.clone(),
        auth,
        store,
        core: core.clone(),
        certs,
    };
    let app = build_router(app_state);

    let listener = match TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(e) => {
            error!("failed to bind panel HTTP server on {bind_addr}: {e}");
            core.close().await;
            std::process::exit(1);
        }
    };

    info!(
        "Concord Server Panel listening on http://{}{} (version={}, workers={})",
        bind_addr, cfg.base_path, cfg.version, cfg.worker_threads
    );

    let res = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;

    if let Err(e) = res {
        error!("HTTP server error: {e}");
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
