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

pub fn build_router(state: AppState, viewer_dir: Option<PathBuf>) -> Router {
    let uploads_dir = state.store.uploads_dir();
    let _ = std::fs::create_dir_all(&uploads_dir);

    let mut router = Router::new()
        .route("/api/health", get(health_handler))
        .route("/api/a2ui/surfaces", get(surfaces_handler))
        .route("/api/a2ui/action", post(action_handler))
        .route("/api/a2ui/events", get(sse_events_handler))
        .route("/mcp", post(mcp_http_handler))
        .nest_service("/api/uploads", ServeDir::new(&uploads_dir))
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

    router
}

pub async fn run_http_server(
    store: TodoStore,
    host: String,
    port: u16,
    viewer_dir: Option<PathBuf>,
) -> std::io::Result<()> {
    let state = AppState::new(store);

    // Background watcher: keeps a persistent SQLite connection so PRAGMA data_version
    // increments whenever any other connection (e.g. an external `tdwa mcp` stdio process)
    // commits a write, pushing live A2UI `updateDataModel` events to connected viewers.
    let watcher_state = state.clone();
    tokio::spawn(async move {
        let watch_conn = match watcher_state.store.open_watcher_connection() {
            Ok(c) => c,
            Err(err) => {
                eprintln!("[tdwa] SQLite watcher connection error: {err}");
                return;
            }
        };
        let mut last_ver: i64 = watch_conn
            .pragma_query_value(None, "data_version", |r| r.get(0))
            .unwrap_or(0);
        let mut ticker = tokio::time::interval(Duration::from_millis(500));
        loop {
            ticker.tick().await;
            if let Ok(ver) =
                watch_conn.pragma_query_value::<i64, _>(None, "data_version", |r| r.get(0))
                && ver != last_ver
            {
                last_ver = ver;
                watcher_state
                    .broadcast_refresh(Some("Synced external SQLite update from AI agent.".into()))
                    .await;
            }
        }
    });

    let router = build_router(state, viewer_dir);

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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use chrono::Utc;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn json_body(resp: axum::response::Response) -> Value {
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn http_endpoints_health_mcp_action_and_uploads() {
        let db_path = std::env::temp_dir().join(format!(
            "tdwa_http_test_{}.db",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let store = TodoStore::open(&db_path).expect("open store");
        let state = AppState::new(store.clone());
        let app = build_router(state, None);

        // 1. Health endpoint
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = json_body(resp).await;
        assert_eq!(body["status"], "ok");
        assert_eq!(body["a2uiVersion"], "1.0");

        // 2. Initial A2UI surfaces
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/a2ui/surfaces")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = json_body(resp).await;
        assert_eq!(body["messages"].as_array().unwrap().len(), 6);

        // 3. Streamable HTTP MCP: notification -> 202 Accepted
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::ACCEPTED);

        // 4. Streamable HTTP MCP: create_project -> 200 OK
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "jsonrpc": "2.0",
                            "id": 1,
                            "method": "tools/call",
                            "params": {
                                "name": "create_project",
                                "arguments": { "key": "HTTP", "name": "HTTP Test" }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = json_body(resp).await;
        assert_eq!(body["result"]["isError"], false);

        // 5. A2UI Action: create_ticket -> returns ticket_detail + todo_board updates
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/a2ui/action")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "version": "1.0",
                            "action": {
                                "name": "create_ticket",
                                "surfaceId": "todo_composer",
                                "context": {
                                    "projectKey": "HTTP",
                                    "title": "Action Ticket",
                                    "description": "Created via HTTP action",
                                    "content": "$E = mc^2$",
                                    "status": ["in_progress"]
                                }
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = json_body(resp).await;
        assert!(body["messages"].as_array().unwrap().len() >= 4);

        // 6. Local image upload serving + 404 check
        let tmp_img = std::env::temp_dir().join("tdwa_http_img.svg");
        std::fs::write(&tmp_img, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
        let url = store.store_local_image(&tmp_img).unwrap();
        let _ = std::fs::remove_file(&tmp_img);

        let resp = app
            .clone()
            .oneshot(Request::builder().uri(&url).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/uploads/does_not_exist.png")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);

        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(store.uploads_dir());
    }
}
