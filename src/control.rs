use crate::app::App;
use crate::limits::*;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, RwLock};
use subtle::ConstantTimeEq;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

type Clients = Arc<Mutex<HashMap<Uuid, (u64, UnboundedSender<String>, CancellationToken)>>>;

#[derive(Clone)]
pub struct ClientsHandle(Clients);

impl ClientsHandle {
    pub fn send(&self, ids: &[Uuid], message: &str) -> Result<(), String> {
        if message.is_empty() || message.chars().count() > MAX_NEXUS_CMD {
            return Err("Enter a command of up to 16,000 characters.".into());
        }
        let g = self.0.lock().unwrap();
        let sent = ids
            .iter()
            .filter(|id| {
                g.get(id)
                    .is_some_and(|(_, tx, _)| tx.send(message.to_string()).is_ok())
            })
            .count();
        if sent == 0 {
            Err("None of the selected accounts has a connected Nexus client.".into())
        } else {
            Ok(())
        }
    }
}

pub struct ControlServer {
    pub port: u16,
    token: Arc<RwLock<String>>,
    clients: Clients,
    stop: CancellationToken,
    running: Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Clone)]
struct Shared {
    app: Arc<App>,
    port: u16,
    token: Arc<RwLock<String>>,
    clients: Clients,
    stop: CancellationToken,
    counter: Arc<std::sync::atomic::AtomicU64>,
}

pub fn authorized(expected_token: &str, supplied: Option<&str>) -> bool {
    if expected_token.len() < MIN_SECRET_LEN {
        return false;
    }
    let expected = format!("Bearer {expected_token}");
    let supplied = supplied.unwrap_or("");
    expected.len() == supplied.len() && expected.as_bytes().ct_eq(supplied.as_bytes()).into()
}

impl ControlServer {
    pub fn start(app: Arc<App>, port: u16, token: String) -> Result<Self, String> {
        let listener =
            std::net::TcpListener::bind(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let token = Arc::new(RwLock::new(token));
        let clients: Clients = Arc::new(Mutex::new(HashMap::new()));
        let stop = CancellationToken::new();
        let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let shared = Shared {
            app: app.clone(),
            port,
            token: token.clone(),
            clients: clients.clone(),
            stop: stop.clone(),
            counter: Arc::new(0.into()),
        };
        let router = Router::new()
            .route("/v1/state", get(state))
            .route("/v1/launch", post(command))
            .route("/v1/refresh", post(command))
            .route("/v1/stop", post(command))
            .route("/Nexus", get(nexus))
            .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
            .layer(middleware::from_fn_with_state(shared.clone(), guard))
            .with_state(shared);
        let (flag, shutdown) = (running.clone(), stop.clone());
        let handle = tokio::runtime::Handle::current();
        handle.spawn(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { flag.store(false, std::sync::atomic::Ordering::SeqCst); return };
            let served = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(async move { shutdown.cancelled().await }).await;
            flag.store(false, std::sync::atomic::Ordering::SeqCst);
            if served.is_err() && !app.lifetime.is_cancelled() { app.log("Local API listener stopped unexpectedly. Save local control settings to restart it.", "error"); }
        });
        Ok(Self {
            port,
            token,
            clients,
            stop,
            running,
        })
    }

    pub fn is_running(&self) -> bool {
        self.running.load(std::sync::atomic::Ordering::SeqCst) && !self.stop.is_cancelled()
    }
    pub fn connected(&self, id: Uuid) -> bool {
        self.clients
            .lock()
            .unwrap()
            .get(&id)
            .is_some_and(|(_, tx, _)| !tx.is_closed())
    }
    pub fn clients_handle(&self) -> ClientsHandle {
        ClientsHandle(self.clients.clone())
    }
    pub fn rotate(&self, value: String) {
        *self.token.write().unwrap() = value;
        self.drop_clients();
    }
    fn drop_clients(&self) {
        let mut g = self.clients.lock().unwrap();
        for (_, _, kill) in g.values() {
            kill.cancel();
        }
        g.clear();
    }
    pub fn stop(&self) {
        self.stop.cancel();
        self.drop_clients();
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn deny(status: StatusCode, message: &str) -> Response {
    (
        status,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "error": message })),
    )
        .into_response()
}

async fn guard(
    State(s): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let headers: &HeaderMap = request.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !host.eq_ignore_ascii_case(&format!("127.0.0.1:{}", s.port)) {
        return deny(StatusCode::FORBIDDEN, "Unexpected Host header.");
    }
    let supplied = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    let token = s.token.read().unwrap().clone();
    if !peer.ip().is_loopback() || !authorized(&token, supplied) {
        return deny(StatusCode::UNAUTHORIZED, "Unauthorized");
    }
    if headers.contains_key(header::ORIGIN) {
        return deny(
            StatusCode::FORBIDDEN,
            "Browser-origin requests are not accepted.",
        );
    }
    next.run(request).await
}

async fn state(State(s): State<Shared>) -> Response {
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store")],
        Json(s.app.state()),
    )
        .into_response()
}
//scooby dooby doo where are you
async fn command(State(s): State<Shared>, request: Request) -> Response {
    let action = request
        .uri()
        .path()
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    let supplied = request.headers().get(header::AUTHORIZATION).cloned();
    let bytes = match axum::body::to_bytes(request.into_body(), MAX_BODY_BYTES).await {
        Ok(b) => b,
        Err(_) => {
            return deny(
                StatusCode::PAYLOAD_TOO_LARGE,
                "A bounded JSON body is required.",
            );
        }
    };
    let payload: Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => {
            s.app
                .log("Local API request contained invalid JSON.", "warning");
            return deny(
                StatusCode::BAD_REQUEST,
                "Request failed. Check account IDs, parameters, and the activity log.",
            );
        }
    };
    // The body may have arrived after the token was rotated or the API disabled.
    let supplied = supplied.as_ref().and_then(|v| v.to_str().ok());
    if s.stop.is_cancelled() || !authorized(&s.token.read().unwrap(), supplied) {
        return deny(StatusCode::UNAUTHORIZED, "Unauthorized");
    }
    // Spawned so a client that disconnects cannot drop a launch half way.
    let app = s.app.clone();
    let task = tokio::spawn(async move { app.command(&action, &payload).await });
    match task.await.unwrap_or_else(|_| Err("Request failed.".into())) {
        Ok(result) => (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "no-store")],
            Json(json!({ "ok": true, "result": result })),
        )
            .into_response(),
        Err(_) => {
            s.app.log(
                "Local API request failed. Check account IDs and request parameters.",
                "warning",
            );
            deny(
                StatusCode::BAD_REQUEST,
                "Request failed. Check account IDs, parameters, and the activity log.",
            )
        }
    }
}

async fn nexus(
    State(s): State<Shared>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let Some(id) = q.get("accountId").and_then(|v| Uuid::parse_str(v).ok()) else {
        return deny(StatusCode::BAD_REQUEST, "accountId required");
    };
    if s.app.find(id).is_err() {
        return deny(
            StatusCode::BAD_REQUEST,
            "Request failed. Check account IDs, parameters, and the activity log.",
        );
    }
    upgrade
        .max_message_size(MAX_WS_BYTES)
        .on_upgrade(move |socket| serve_socket(s, id, headers, socket))
}

async fn serve_socket(s: Shared, id: Uuid, headers: HeaderMap, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = unbounded_channel::<String>();
    let serial = s.counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let kill = CancellationToken::new();
    {
        let mut clients = s.clients.lock().unwrap();
        // Checked under the lock: the token may have rotated since `guard` ran.
        let supplied = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        if !authorized(&s.token.read().unwrap(), supplied) {
            return;
        }
        if let Some((_, _, old)) = clients.insert(id, (serial, tx.clone(), kill.clone())) {
            old.cancel();
        }
    }
    s.app.info("Nexus client connected.");
    s.app.notify();
    let writer = tokio::spawn(async move {
        while let Some(m) = rx.recv().await {
            if sink.send(Message::Text(m.into())).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    loop {
        tokio::select! {
            _ = s.stop.cancelled() => break,
            _ = kill.cancelled() => break,
            message = stream.next() => {
                let Some(Ok(message)) = message else { break };
                match message {
                    Message::Close(_) => break,
                    Message::Text(text) => {
                        let Ok(doc) = serde_json::from_str::<Value>(&text) else { break };
                        match doc["Name"].as_str().unwrap_or("") {
                            "ping" => { let _ = tx.send("pong".into()); }
                            "Log" => if let Some(content) = doc["Payload"]["Content"].as_str() { s.app.info(&format!("Nexus: {}", content.chars().take(MAX_NEXUS_LOG).collect::<String>())); },
                            _ => {}
                        }
                    }
                    Message::Ping(_) | Message::Pong(_) => {}
                    _ => break,
                }
            }
        }
        if tx.is_closed() {
            break;
        }
    }
    {
        let mut g = s.clients.lock().unwrap();
        if g.get(&id).is_some_and(|(n, _, _)| *n == serial) {
            g.remove(&id);
        }
    }
    writer.abort();
    s.app.notify();
}
