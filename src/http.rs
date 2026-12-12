use crate::a2ui::{
    A2uiActionEnvelope, ViewState, build_initial_messages, build_refresh_messages, handle_action,
};
use crate::db::TodoStore;
use crate::mcp::handle_mcp_request;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::stream::{self, Stream};
use serde_json::{Value, json};
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, broadcast};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
pub struct AppState {
    pub store: TodoStore,
    pub view: Arc<Mutex<ViewState>>,
    pub tx: broadcast::Sender<Vec<Value>>,
}

impl AppState {
    pub fn new(store: TodoStore) -> Self {
        let (tx, _) = broadcast::channel(128);
        Self {
            store,
            view: Arc::new(Mutex::new(ViewState {
                active_project: "ALL".into(),
                selected_ticket: None,
                notice: "Connected to local SQLite TDWA Server".into(),
            })),
            tx,
        }
    }

    pub async fn broadcast_refresh(&self, notice: Option<String>) {
        let mut view = self.view.lock().await;
        if let Some(n) = notice {
            view.notice = n;
        }
        if let Ok(msgs) = build_refresh_messages(&self.store, &view) {
            let _ = self.tx.send(msgs);
        }
    }
}

pub async fn run_http_server(
    store: TodoStore,
    host: String,
    port: u16,
    viewer_dir: Option<PathBuf>,
) -> std::io::Result<()> {
    let state = AppState::new(store);

    // Background watcher: detects external SQLite writes (e.g. from `tdwa mcp` stdio agents!)
    // via SQLite PRAGMA data_version and pushes live A2UI `updateDataModel` events to connected viewers.
    let watcher_state = state.clone();
    tokio::spawn(async move {
        let mut last_ver = watcher_state.store.data_version().unwrap_or(0);
        let mut ticker = tokio::time::interval(Duration::from_millis(600));
        loop {
            ticker.tick().await;
            if let Ok(ver) = watcher_state.store.data_version()
                && ver != last_ver
            {
                last_ver = ver;
                watcher_state
                    .broadcast_refresh(Some("Synced external SQLite update from AI agent.".into()))
                    .await;
            }
        }
    });

    let mut router = Router::new()
        .route("/api/health", get(health_handler))
        .route("/api/a2ui/surfaces", get(surfaces_handler))
        .route("/api/a2ui/action", post(action_handler))
        .route("/api/a2ui/events", get(sse_events_handler))
        .route("/mcp", post(mcp_http_handler))
        .layer(CorsLayer::permissive())
        .with_state(state);

    if let Some(dir) = viewer_dir
        && dir.exists()
    {
        let index = dir.join("index.html");
        let service = ServeDir::new(&dir).not_found_service(ServeFile::new(index));
        router = router.fallback_service(service);
        eprintln!("[tdwa] Serving A2UI viewer from {}", dir.display());
    }

    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    eprintln!("[tdwa] HTTP + MCP + A2UI SSE server listening on http://{addr}");
    eprintln!("[tdwa]   - Viewer:          http://{addr}/");
    eprintln!("[tdwa]   - MCP (HTTP):      http://{addr}/mcp");
    eprintln!("[tdwa]   - A2UI SSE stream: http://{addr}/api/a2ui/events");
    eprintln!("[tdwa]   - A2UI actions:    http://{addr}/api/a2ui/action");

    axum::serve(listener, router).await
}

async fn health_handler(State(state): State<AppState>) -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "db": state.store.path().display().to_string(),
        "a2uiVersion": "1.0"
    }))
}

async fn surfaces_handler(State(state): State<AppState>) -> impl IntoResponse {
    let view = state.view.lock().await;
    match build_initial_messages(&state.store, &view) {
        Ok(msgs) => (StatusCode::OK, Json(json!({ "messages": msgs }))).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": err.to_string() })),
        )
            .into_response(),
    }
}

async fn action_handler(
    State(state): State<AppState>,
    Json(envelope): Json<A2uiActionEnvelope>,
) -> impl IntoResponse {
    let mut view = state.view.lock().await;
    let msgs = handle_action(&state.store, &mut view, &envelope.action);
    drop(view);
    let _ = state.tx.send(msgs.clone());
    (StatusCode::OK, Json(json!({ "messages": msgs })))
}

async fn sse_events_handler(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let initial_msgs = {
        let view = state.view.lock().await;
        build_initial_messages(&state.store, &view).unwrap_or_default()
    };
    let rx = state.tx.subscribe();

    let init_payload = serde_json::to_string(&initial_msgs).unwrap_or_else(|_| "[]".to_string());
    let init_stream = stream::once(async move {
        Ok::<Event, Infallible>(Event::default().event("a2ui").data(init_payload))
    });

    let live_stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(batch) => {
            let payload = serde_json::to_string(&batch).unwrap_or_else(|_| "[]".to_string());
            Some(Ok::<Event, Infallible>(
                Event::default().event("a2ui").data(payload),
            ))
        }
        Err(_) => None,
    });

    Sse::new(init_stream.chain(live_stream)).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keepalive"),
    )
}

async fn mcp_http_handler(
    State(state): State<AppState>,
    Json(req): Json<Value>,
) -> impl IntoResponse {
    let outcome = handle_mcp_request(&state.store, &req);
    if outcome.mutated_db {
        state
            .broadcast_refresh(Some("Updated via MCP tool call.".into()))
            .await;
    }
    match outcome.response {
        Some(resp) => (StatusCode::OK, Json(resp)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}
