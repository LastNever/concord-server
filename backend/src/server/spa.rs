use axum::body::Body;
use axum::http::{header, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "assets/dist"]
struct WebAssets;

pub async fn serve_spa(uri: Uri, base_path: &str) -> Response {
    let raw_path = uri.path();
    let rel = if !base_path.is_empty() {
        raw_path
            .strip_prefix(base_path)
            .unwrap_or(raw_path)
    } else {
        raw_path
    };

    if rel.starts_with("/api/") || rel == "/api" {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "api endpoint not found" })),
        )
            .into_response();
    }

    let trimmed = rel.trim_start_matches('/');
    if trimmed.is_empty() || trimmed == "." {
        return serve_index(base_path);
    }

    let clean = clean_asset_path(trimmed);
    if !clean.is_empty() {
        if let Some(asset) = WebAssets::get(&clean) {
            let mime = mime_guess::from_path(&clean)
                .first_or_octet_stream()
                .to_string();
            let mut resp = Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime);
            if clean.starts_with("assets/") {
                resp = resp.header(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=31536000, immutable"),
                );
            }
            return resp
                .body(Body::from(asset.data.into_owned()))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    }

    serve_index(base_path)
}

fn clean_asset_path(raw: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in raw.split('/') {
        match seg {
            "" | "." => continue,
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn serve_index(base_path: &str) -> Response {
    match WebAssets::get("index.html") {
        Some(asset) => {
            let mut html = String::from_utf8_lossy(asset.data.as_ref()).into_owned();
            // Inject <base> and panel base path so relative ./assets/ and API/WS calls
            // work seamlessly behind secret paths (with or without a trailing slash).
            let base_tag = if base_path.is_empty() {
                String::new()
            } else {
                format!("<base href=\"{base_path}/\" />")
            };
            let script = format!(
                "{base_tag}<script>window.__CONCORD_BASE_PATH__={};</script>",
                serde_json::to_string(base_path).unwrap_or_else(|_| "\"\"".to_string())
            );
            if html.contains("</head>") {
                html = html.replacen("</head>", &format!("{script}</head>"), 1);
            }
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
                .header(header::CACHE_CONTROL, "no-cache")
                .body(Body::from(html))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        None => (StatusCode::INTERNAL_SERVER_ERROR, "UI assets missing").into_response(),
    }
}
