use axum::{routing::get, Json, Router};
use serde_json::{json, Value};

pub mod roblox;
pub mod system;

pub fn api_router() -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/system", get(system::get_system))
        .merge(roblox::servers_router())
        .nest("/roblox", roblox::roblox_router())
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}
