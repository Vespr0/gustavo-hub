use axum::{
    http::{header, StatusCode},
    response::{Html, IntoResponse},
    routing::get,
    Router,
};

mod routes;

const INDEX_HTML: &str = include_str!("../static/index.html");
const APP_CSS: &str = include_str!("../static/app.css");
const APP_JS: &str = include_str!("../static/app.js");

pub fn app_router() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/static/app.css", get(app_css))
        .route("/static/app.js", get(app_js))
        .nest("/api", routes::api_router())
}

async fn index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn app_css() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        APP_CSS,
    )
}

async fn app_js() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        APP_JS,
    )
}

#[tokio::main]
async fn main() {
    let addr = std::env::var("GUSTAVO_ADDR").unwrap_or_else(|_| "127.0.0.1:8000".to_string());
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("failed to bind {addr}: {e}"));

    println!("gustavo-hub listening on http://{addr}");

    axum::serve(listener, app_router())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server error");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use serde_json::Value;
    use tower::ServiceExt;

    #[tokio::test]
    async fn get_index_returns_html() {
        let res = app_router()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8(body.to_vec()).unwrap();
        assert!(text.contains("Gustavo Hub"));
    }

    #[tokio::test]
    async fn get_health_returns_ok() {
        let res = app_router()
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["status"], "ok");
    }

    #[tokio::test]
    async fn get_system_returns_expected_schema() {
        let res = app_router()
            .oneshot(
                Request::builder()
                    .uri("/api/system")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let json: Value = serde_json::from_slice(&body).unwrap();

        assert!(json["hostname"].is_string());
        assert!(json["timestamp"].is_u64());
        assert!(json["uptime_seconds"].is_u64());
        assert!(json["uptime_human"].is_string());

        assert!(json["cpu"]["percent"].is_number());
        assert!(json["cpu"]["cores"].is_u64());
        assert_eq!(json["cpu"]["load_avg"].as_array().unwrap().len(), 3);

        assert!(json["memory"]["total_mb"].is_number());
        assert!(json["memory"]["used_mb"].is_number());
        assert!(json["memory"]["available_mb"].is_number());
        assert!(json["memory"]["percent"].is_number());

        assert!(json["swap"]["total_mb"].is_number());
        assert!(json["swap"]["used_mb"].is_number());
        assert!(json["swap"]["free_mb"].is_number());
        assert!(json["swap"]["percent"].is_number());

        assert!(json["disk"]["mount"].is_string());
        assert!(json["disk"]["total_gb"].is_number());
        assert!(json["disk"]["used_gb"].is_number());
        assert!(json["disk"]["free_gb"].is_number());
        assert!(json["disk"]["percent"].is_number());

        let services = json["services"].as_array().unwrap();
        assert!(!services.is_empty());
        assert!(services[0]["name"].is_string());
        assert!(services[0]["status"].is_string());
    }

    #[tokio::test]
    async fn get_static_assets_return_ok() {
        for (path, expected_ct) in [
            ("/static/app.css", "text/css"),
            ("/static/app.js", "application/javascript"),
        ] {
            let res = app_router()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();

            assert_eq!(res.status(), StatusCode::OK);
            let ct = res
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap();
            assert!(ct.contains(expected_ct));
        }
    }
}
