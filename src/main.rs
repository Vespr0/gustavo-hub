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

    #[tokio::test]
    async fn roblox_auth_and_heartbeat_and_events_flow() {
        use crate::routes::roblox::{
            roblox_router_with_state, servers_router_with_state, unix_secs_to_date_string,
            RobloxHubConfig, RobloxHubState,
        };
        use std::sync::Arc;

        assert_eq!(unix_secs_to_date_string(0), "1970-01-01");
        assert_eq!(unix_secs_to_date_string(1_733_580_000), "2024-12-07");

        let temp_dir = std::env::temp_dir().join(format!(
            "gustavo-hub-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        let state = Arc::new(RobloxHubState::new(RobloxHubConfig {
            api_token: Some("secret-test-token".to_string()),
            data_dir: temp_dir.clone(),
            retention_days: 30,
        }));

        let app = Router::new().nest(
            "/api",
            Router::new()
                .merge(servers_router_with_state(state.clone()))
                .nest("/roblox", roblox_router_with_state(state.clone())),
        );

        // 1. Missing token -> 401
        let unauth = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/roblox/heartbeat")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"server_id":"srv-1","place_id":10}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // 2. Heartbeat with X-Api-Key -> 200
        let hb_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/roblox/heartbeat")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-api-key", "secret-test-token")
                    .body(Body::from(
                        r#"{
                            "server_id":"srv-live-1",
                            "place_id":999,
                            "is_private_server":true,
                            "is_studio":false,
                            "phase":"InGame",
                            "level":"CTF",
                            "player_count":1,
                            "players":[{"user_id":42,"name":"Vespr","display_name":"Vespr"}],
                            "uptime_sec":15
                        }"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(hb_ok.status(), StatusCode::OK);

        // 3. Batched events with Authorization: Bearer -> 200 and persisted
        let ev_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/roblox/events")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, "Bearer secret-test-token")
                    .body(Body::from(
                        r#"{
                            "server_id":"srv-live-1",
                            "place_id":999,
                            "is_studio":false,
                            "events":[
                                {"type":"player_join","user_id":42,"name":"Vespr","display_name":"Vespr","phase":"Lobby","level":"MainMenuMap"}
                            ]
                        }"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ev_ok.status(), StatusCode::OK);

        // 4. Dashboard GET /api/servers reflects server + join event
        let dash = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/servers")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dash.status(), StatusCode::OK);
        let dash_body = dash.into_body().collect().await.unwrap().to_bytes();
        let dash_json: Value = serde_json::from_slice(&dash_body).unwrap();
        assert_eq!(dash_json["active_server_count"], 1);
        assert_eq!(dash_json["live_server_count"], 1);
        assert_eq!(dash_json["studio_server_count"], 0);
        assert_eq!(dash_json["total_players"], 1);
        assert_eq!(dash_json["servers"][0]["server_id"], "srv-live-1");
        assert_eq!(dash_json["recent_events"][0]["type"], "player_join");
        assert_eq!(dash_json["recent_events"][0]["name"], "Vespr");

        // 5. Heartbeat with closing: true removes server
        let close_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/roblox/heartbeat")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-api-key", "secret-test-token")
                    .body(Body::from(
                        r#"{"server_id":"srv-live-1","place_id":999,"closing":true}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(close_ok.status(), StatusCode::OK);

        let dash_after = app
            .oneshot(
                Request::builder()
                    .uri("/api/servers")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let dash_after_body = dash_after.into_body().collect().await.unwrap().to_bytes();
        let dash_after_json: Value = serde_json::from_slice(&dash_after_body).unwrap();
        assert_eq!(dash_after_json["active_server_count"], 0);
        assert_eq!(dash_after_json["total_players"], 0);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn roblox_unconfigured_token_returns_503() {
        use crate::routes::roblox::{roblox_router_with_state, RobloxHubConfig, RobloxHubState};
        use std::sync::Arc;

        let temp_dir = std::env::temp_dir().join("gustavo-hub-test-unconfigured");
        let state = Arc::new(RobloxHubState::new(RobloxHubConfig {
            api_token: None,
            data_dir: temp_dir,
            retention_days: 30,
        }));
        let app = Router::new().nest("/api/roblox", roblox_router_with_state(state));

        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/roblox/heartbeat")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header("x-api-key", "anything")
                    .body(Body::from(r#"{"server_id":"s1","place_id":1}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
