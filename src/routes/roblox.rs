use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use tokio::sync::RwLock;

const DEFAULT_DATA_DIR: &str = "./data";
const DEFAULT_RETENTION_DAYS: u64 = 30;
const STALE_SERVER_TTL_SEC: u64 = 65;
const MAX_RECENT_EVENTS: usize = 300;
const MAX_EVENTS_PER_BATCH: usize = 100;
const MAX_PLAYERS_PER_SERVER: usize = 200;

static DEFAULT_HUB_STATE: OnceLock<Arc<RobloxHubState>> = OnceLock::new();

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerInfo {
    pub user_id: i64,
    pub name: String,
    pub display_name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct HeartbeatPayload {
    pub server_id: String,
    pub place_id: u64,
    #[serde(default)]
    pub is_private_server: bool,
    #[serde(default)]
    pub is_studio: bool,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub player_count: usize,
    #[serde(default)]
    pub players: Vec<PlayerInfo>,
    #[serde(default)]
    pub uptime_sec: u64,
    #[serde(default)]
    pub closing: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ServerRecord {
    pub server_id: String,
    pub place_id: u64,
    pub is_private_server: bool,
    pub is_studio: bool,
    pub phase: String,
    pub level: String,
    pub player_count: usize,
    pub players: Vec<PlayerInfo>,
    pub uptime_sec: u64,
    pub first_seen_at: u64,
    pub last_seen_at: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct IncomingEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    #[serde(default)]
    pub ts: Option<u64>,
    #[serde(default)]
    pub user_id: Option<i64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub phase: Option<String>,
    #[serde(default)]
    pub level: Option<String>,
    #[serde(default)]
    pub meta: Option<Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EventsBatchPayload {
    pub server_id: String,
    pub place_id: u64,
    #[serde(default)]
    pub is_studio: bool,
    pub events: Vec<IncomingEvent>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub ts: u64,
    pub server_id: String,
    pub place_id: u64,
    pub is_studio: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ServersDashboardResponse {
    pub timestamp: u64,
    pub active_server_count: usize,
    pub live_server_count: usize,
    pub studio_server_count: usize,
    pub total_players: usize,
    pub servers: Vec<ServerRecord>,
    pub recent_events: Vec<StoredEvent>,
}

pub struct RobloxHubConfig {
    pub api_token: Option<String>,
    pub data_dir: PathBuf,
    pub retention_days: u64,
}

impl RobloxHubConfig {
    pub fn from_env() -> Self {
        let api_token = std::env::var("ROBLOX_API_TOKEN")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let data_dir = std::env::var("GUSTAVO_DATA_DIR")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_DATA_DIR));

        let retention_days = std::env::var("GUSTAVO_RETENTION_DAYS")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|&d| d > 0)
            .unwrap_or(DEFAULT_RETENTION_DAYS);

        Self {
            api_token,
            data_dir,
            retention_days,
        }
    }
}

struct InnerState {
    servers: HashMap<String, ServerRecord>,
    recent_events: VecDeque<StoredEvent>,
    last_prune_day: Option<String>,
}

pub struct RobloxHubState {
    config: RobloxHubConfig,
    inner: RwLock<InnerState>,
    file_lock: tokio::sync::Mutex<()>,
}

impl RobloxHubState {
    pub fn new(config: RobloxHubConfig) -> Self {
        let recent_events = load_recent_events_sync(&config.data_dir, now_unix_secs());
        Self {
            config,
            inner: RwLock::new(InnerState {
                servers: HashMap::new(),
                recent_events,
                last_prune_day: None,
            }),
            file_lock: tokio::sync::Mutex::new(()),
        }
    }
}

fn default_state() -> Arc<RobloxHubState> {
    DEFAULT_HUB_STATE
        .get_or_init(|| Arc::new(RobloxHubState::new(RobloxHubConfig::from_env())))
        .clone()
}

pub fn roblox_router() -> Router {
    roblox_router_with_state(default_state())
}

pub fn servers_router() -> Router {
    servers_router_with_state(default_state())
}

pub fn roblox_router_with_state(state: Arc<RobloxHubState>) -> Router {
    Router::new()
        .route("/heartbeat", post(post_heartbeat))
        .route("/events", post(post_events))
        .with_state(state)
}

pub fn servers_router_with_state(state: Arc<RobloxHubState>) -> Router {
    Router::new()
        .route("/servers", get(get_servers))
        .with_state(state)
}

async fn post_heartbeat(
    State(state): State<Arc<RobloxHubState>>,
    headers: HeaderMap,
    Json(payload): Json<HeartbeatPayload>,
) -> Response {
    if let Some(err_resp) = verify_api_key(&state.config, &headers) {
        return err_resp;
    }

    let server_id = payload.server_id.trim();
    if server_id.is_empty() || server_id.len() > 128 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "server_id must be 1..=128 chars" })),
        )
            .into_response();
    }

    let now = now_unix_secs();
    let mut guard = state.inner.write().await;
    prune_stale_servers(&mut guard.servers, now);

    if payload.closing {
        let removed = guard.servers.remove(server_id).is_some();
        return (
            StatusCode::OK,
            Json(json!({
                "status": if removed { "removed" } else { "ignored" },
                "server_id": server_id,
                "server_time": now,
            })),
        )
            .into_response();
    }

    let mut players = payload.players;
    if players.len() > MAX_PLAYERS_PER_SERVER {
        players.truncate(MAX_PLAYERS_PER_SERVER);
    }
    let player_count = payload.player_count.max(players.len());

    let first_seen_at = guard
        .servers
        .get(server_id)
        .map(|existing| existing.first_seen_at)
        .unwrap_or(now);

    let record = ServerRecord {
        server_id: server_id.to_string(),
        place_id: payload.place_id,
        is_private_server: payload.is_private_server,
        is_studio: payload.is_studio,
        phase: if payload.phase.is_empty() {
            "Unknown".to_string()
        } else {
            payload.phase
        },
        level: if payload.level.is_empty() {
            "Unknown".to_string()
        } else {
            payload.level
        },
        player_count,
        players,
        uptime_sec: payload.uptime_sec,
        first_seen_at,
        last_seen_at: now,
    };

    guard.servers.insert(server_id.to_string(), record);

    (
        StatusCode::OK,
        Json(json!({
            "status": "ok",
            "server_time": now,
        })),
    )
        .into_response()
}

async fn post_events(
    State(state): State<Arc<RobloxHubState>>,
    headers: HeaderMap,
    Json(payload): Json<EventsBatchPayload>,
) -> Response {
    if let Some(err_resp) = verify_api_key(&state.config, &headers) {
        return err_resp;
    }

    let server_id = payload.server_id.trim();
    if server_id.is_empty() || server_id.len() > 128 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "server_id must be 1..=128 chars" })),
        )
            .into_response();
    }

    if payload.events.len() > MAX_EVENTS_PER_BATCH {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("events batch exceeds max {MAX_EVENTS_PER_BATCH}") })),
        )
            .into_response();
    }

    let now = now_unix_secs();
    let mut normalized = Vec::with_capacity(payload.events.len());
    for ev in payload.events {
        let ev_type = ev.event_type.trim();
        if ev_type.is_empty() || ev_type.len() > 64 {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "event.type must be 1..=64 chars" })),
            )
                .into_response();
        }
        normalized.push(StoredEvent {
            event_type: ev_type.to_string(),
            ts: ev.ts.unwrap_or(now),
            server_id: server_id.to_string(),
            place_id: payload.place_id,
            is_studio: payload.is_studio,
            user_id: ev.user_id,
            name: ev.name,
            display_name: ev.display_name,
            phase: ev.phase,
            level: ev.level,
            meta: ev.meta,
        });
    }

    let accepted = normalized.len();
    if accepted > 0 {
        if let Err(err) = append_events_to_disk(&state, &normalized, now).await {
            eprintln!("gustavo-hub failed writing events to disk: {err}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "failed to persist events" })),
            )
                .into_response();
        }

        let mut guard = state.inner.write().await;
        for ev in normalized {
            if guard.recent_events.len() >= MAX_RECENT_EVENTS {
                guard.recent_events.pop_front();
            }
            guard.recent_events.push_back(ev);
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "status": "ok",
            "accepted": accepted,
            "server_time": now,
        })),
    )
        .into_response()
}

async fn get_servers(State(state): State<Arc<RobloxHubState>>) -> Json<ServersDashboardResponse> {
    let now = now_unix_secs();
    let mut guard = state.inner.write().await;
    prune_stale_servers(&mut guard.servers, now);

    let mut servers: Vec<ServerRecord> = guard.servers.values().cloned().collect();
    servers.sort_by(|a, b| {
        a.is_studio
            .cmp(&b.is_studio)
            .then_with(|| b.player_count.cmp(&a.player_count))
            .then_with(|| b.last_seen_at.cmp(&a.last_seen_at))
    });

    let active_server_count = servers.len();
    let studio_server_count = servers.iter().filter(|s| s.is_studio).count();
    let live_server_count = active_server_count.saturating_sub(studio_server_count);
    let total_players = servers.iter().map(|s| s.player_count).sum();

    let recent_events: Vec<StoredEvent> = guard.recent_events.iter().rev().cloned().collect();

    Json(ServersDashboardResponse {
        timestamp: now,
        active_server_count,
        live_server_count,
        studio_server_count,
        total_players,
        servers,
        recent_events,
    })
}

fn verify_api_key(config: &RobloxHubConfig, headers: &HeaderMap) -> Option<Response> {
    let Some(expected) = config.api_token.as_deref() else {
        return Some(
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "error": "ROBLOX_API_TOKEN is not configured on server" })),
            )
                .into_response(),
        );
    };

    let provided = extract_api_token(headers);
    match provided {
        Some(token) if constant_time_eq(token.as_bytes(), expected.as_bytes()) => None,
        _ => Some(
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "unauthorized" })),
            )
                .into_response(),
        ),
    }
}

fn extract_api_token(headers: &HeaderMap) -> Option<&str> {
    if let Some(val) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }

    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        let trimmed = auth.trim();
        if let Some(rest) = trimmed
            .strip_prefix("Bearer ")
            .or_else(|| trimmed.strip_prefix("bearer "))
        {
            let token = rest.trim();
            if !token.is_empty() {
                return Some(token);
            }
        }
    }

    None
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff: u8 = if a.len() == b.len() { 0 } else { 1 };
    for i in 0..max_len {
        let ba = a.get(i).copied().unwrap_or(0);
        let bb = b.get(i).copied().unwrap_or(0);
        diff |= ba ^ bb;
    }
    diff == 0
}

fn prune_stale_servers(servers: &mut HashMap<String, ServerRecord>, now: u64) {
    servers.retain(|_, rec| now.saturating_sub(rec.last_seen_at) <= STALE_SERVER_TTL_SEC);
}

async fn append_events_to_disk(
    state: &RobloxHubState,
    events: &[StoredEvent],
    now: u64,
) -> std::io::Result<()> {
    let _file_guard = state.file_lock.lock().await;
    tokio::fs::create_dir_all(&state.config.data_dir).await?;

    let date_str = unix_secs_to_date_string(now);
    let file_path = state
        .config
        .data_dir
        .join(format!("events-{date_str}.jsonl"));

    let mut buffer = String::new();
    for ev in events {
        if let Ok(line) = serde_json::to_string(ev) {
            buffer.push_str(&line);
            buffer.push('\n');
        }
    }

    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file_path)
        .await?;
    file.write_all(buffer.as_bytes()).await?;
    file.flush().await?;

    let should_prune = {
        let guard = state.inner.read().await;
        guard.last_prune_day.as_deref() != Some(date_str.as_str())
    };
    if should_prune {
        prune_old_event_files(&state.config.data_dir, now, state.config.retention_days).await;
        let mut guard = state.inner.write().await;
        guard.last_prune_day = Some(date_str);
    }

    Ok(())
}

async fn prune_old_event_files(data_dir: &Path, now: u64, retention_days: u64) {
    let cutoff_secs = now.saturating_sub(retention_days.saturating_mul(86_400));
    let cutoff_date = unix_secs_to_date_string(cutoff_secs);

    let Ok(mut entries) = tokio::fs::read_dir(data_dir).await else {
        return;
    };

    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if let Some(date_part) = name_str
            .strip_prefix("events-")
            .and_then(|s| s.strip_suffix(".jsonl"))
        {
            if is_valid_date_str(date_part) && date_part < cutoff_date.as_str() {
                let _ = tokio::fs::remove_file(entry.path()).await;
            }
        }
    }
}

fn load_recent_events_sync(data_dir: &Path, now: u64) -> VecDeque<StoredEvent> {
    let mut ring = VecDeque::with_capacity(MAX_RECENT_EVENTS);
    let date_str = unix_secs_to_date_string(now);
    let file_path = data_dir.join(format!("events-{date_str}.jsonl"));

    let Ok(contents) = std::fs::read_to_string(file_path) else {
        return ring;
    };

    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(ev) = serde_json::from_str::<StoredEvent>(trimmed) {
            if ring.len() >= MAX_RECENT_EVENTS {
                ring.pop_front();
            }
            ring.push_back(ev);
        }
    }
    ring
}

fn is_valid_date_str(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[0..4].iter().all(|c| c.is_ascii_digit())
        && b[5..7].iter().all(|c| c.is_ascii_digit())
        && b[8..10].iter().all(|c| c.is_ascii_digit())
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Converts Unix timestamp seconds to UTC `YYYY-MM-DD` (Howard Hinnant civil-from-days algorithm, pure integer math).
pub fn unix_secs_to_date_string(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}")
}
