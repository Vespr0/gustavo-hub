use axum::{routing::get, Json, Router};
use serde_json::{json, Value};

pub mod system;

pub fn api_router() -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/system", get(system::get_system))
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}
