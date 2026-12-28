use axum::extract::ws::{Message, WebSocket};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message as TungMsg;

use crate::core::CoreManager;

pub async fn proxy_core_get(core: &CoreManager, path_and_query: &str) -> Response {
    let url = format!("http://{}{}", core.core_addr(), path_and_query);
    let client = reqwest::Client::builder().no_proxy().build();
    let Ok(client) = client else {
        return (StatusCode::BAD_GATEWAY, "http client error").into_response();
    };
    match client
        .get(&url)
        .bearer_auth(core.internal_secret())
        .send()
        .await
    {
        Ok(resp) => {
            let status = StatusCode::from_u16(resp.status().as_u16())
                .unwrap_or(StatusCode::BAD_GATEWAY);
            let body = resp.bytes().await.unwrap_or_default();
            (
                status,
                [(axum::http::header::CONTENT_TYPE, "application/json")],
                body,
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            axum::Json(serde_json::json!({ "error": format!("core unavailable: {e}") })),
        )
            .into_response(),
    }
}

pub async fn proxy_core_delete(core: &CoreManager, path_and_query: &str) -> Response {
    let url = format!("http://{}{}", core.core_addr(), path_and_query);
    let client = reqwest::Client::builder().no_proxy().build();
    let Ok(client) = client else {
        return (StatusCode::BAD_GATEWAY, "http client error").into_response();
    };
    match client
        .delete(&url)
        .bearer_auth(core.internal_secret())
        .send()
        .await
    {
        Ok(resp) => {
            let status = StatusCode::from_u16(resp.status().as_u16())
                .unwrap_or(StatusCode::NO_CONTENT);
            status.into_response()
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            axum::Json(serde_json::json!({ "error": format!("core unavailable: {e}") })),
        )
            .into_response(),
    }
}

pub async fn bridge_ws(mut client_ws: WebSocket, core_addr: String, secret: String, ws_path: String) {
    let url = format!("ws://{core_addr}{ws_path}");
    let Ok(mut req) = url.into_client_request() else {
        let _ = client_ws.close().await;
        return;
    };
    if let Ok(hv) = HeaderValue::from_str(&format!("Bearer {secret}")) {
        req.headers_mut().insert("Authorization", hv);
    }

    let Ok((upstream, _)) = tokio_tungstenite::connect_async(req).await else {
        let _ = client_ws.close().await;
        return;
    };

    let (mut up_tx, mut up_rx) = upstream.split();
    let (mut cl_tx, mut cl_rx) = client_ws.split();

    let up_to_client = async {
        while let Some(Ok(msg)) = up_rx.next().await {
            let mapped = match msg {
                TungMsg::Text(t) => Message::Text(t.to_string().into()),
                TungMsg::Binary(b) => Message::Binary(b),
                TungMsg::Ping(p) => Message::Ping(p),
                TungMsg::Pong(p) => Message::Pong(p),
                TungMsg::Close(_) => break,
                _ => continue,
            };
            if cl_tx.send(mapped).await.is_err() {
                break;
            }
        }
    };

    let client_to_up = async {
        while let Some(Ok(msg)) = cl_rx.next().await {
            let mapped = match msg {
                Message::Text(t) => TungMsg::Text(t.to_string().into()),
                Message::Binary(b) => TungMsg::Binary(b),
                Message::Ping(p) => TungMsg::Ping(p),
                Message::Pong(p) => TungMsg::Pong(p),
                Message::Close(_) => break,
            };
            if up_tx.send(mapped).await.is_err() {
                break;
            }
        }
    };

    tokio::select! {
        _ = up_to_client => {}
        _ = client_to_up => {}
    }
}
