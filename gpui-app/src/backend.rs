//! Runs the existing Orbit backend (`App`, plus the WebView `Shell` for sign-in,
//! browser and password windows) on its own thread. The dashboard talks to it
//! with the same actions and payloads as the WebView dashboard.
use crate::{
    app::{App, UserEvent},
    host::Shell,
    limits::WATCH_SECS,
    vault::Vault,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::{run_return::EventLoopExtRunReturn, windows::EventLoopBuilderExtWindows},
    window::{WindowBuilder, WindowId},
};

const START_TIMEOUT: Duration = Duration::from_secs(30);
const STOP_TIMEOUT: Duration = Duration::from_secs(2);

pub enum Message {
    State(Value),
    Reply(u64, Result<Value, String>),
    AccountAccepted,
    Window(u64, WindowEventKind),
    Stopped,
}

pub enum WindowEventKind {
    Open { page: String, title: String },
    Message(Value),
    Focus,
    Closed,
}

enum Call {
    Dashboard(String, Value),
    Window(u64, String),
    WindowClosed(u64),
}

type Calls = Arc<Mutex<HashMap<u64, Call>>>;

/// Cheap handle for sending actions to the backend thread.
#[derive(Clone)]
pub struct Client {
    proxy: EventLoopProxy<UserEvent>,
    window: WindowId,
    calls: Calls,
    next: Arc<AtomicU64>,
}

impl Client {
    pub fn call(&self, action: &str, payload: Value) -> Result<u64, String> {
        self.send(|_| Call::Dashboard(action.to_owned(), payload))
    }

    /// An action from a page the dashboard draws for the backend. The reply
    /// arrives as a `WindowEventKind::Message` carrying the returned ID.
    pub fn window_call(&self, key: u64, action: &str, payload: Value) -> Result<u64, String> {
        self.send(|id| {
            let body = json!({ "id": id.to_string(), "action": action, "payload": payload });
            Call::Window(key, body.to_string())
        })
    }

    pub fn window_closed(&self, key: u64) {
        let _ = self.send(|_| Call::WindowClosed(key));
    }

    fn send(&self, call: impl FnOnce(u64) -> Call) -> Result<u64, String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        lock(&self.calls).insert(id, call(id));
        // Only the request number travels as an event; the payload, which can
        // hold a password or cookie, is handed over in memory.
        let event = UserEvent::Ipc(self.window, id.to_string());
        if self.proxy.send_event(event).is_err() {
            lock(&self.calls).remove(&id);
            return Err("Orbit's background service stopped. Restart Orbit.".into());
        }
        Ok(id)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn parse(json: &str) -> Option<Message> {
    let mut value: Value = serde_json::from_str(json).ok()?;
    match value["type"].as_str()? {
        "state" => Some(Message::State(value["data"].take())),
        "accountAccepted" => Some(Message::AccountAccepted),
        "window" => parse_window(value),
        "result" => {
            let id = value["id"].as_str()?.parse().ok()?;
            let result = if value["ok"].as_bool()? {
                Ok(value["data"].take())
            } else {
                Err(value["error"].as_str().unwrap_or("Request failed.").into())
            };
            Some(Message::Reply(id, result))
        }
        _ => None,
    }
}

fn parse_window(mut value: Value) -> Option<Message> {
    let key = value["key"].as_u64()?;
    let event = match value["event"].as_str()? {
        "open" => WindowEventKind::Open {
            page: value["page"].as_str()?.to_owned(),
            title: value["title"].as_str()?.to_owned(),
        },
        "message" => WindowEventKind::Message(value["message"].take()),
        "focus" => WindowEventKind::Focus,
        "closed" => WindowEventKind::Closed,
        _ => return None,
    };
    Some(Message::Window(key, event))
}

pub struct Backend {
    pub client: Client,
    pub app: Arc<App>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Backend {
    pub fn start(vault: Vault, messages: async_channel::Sender<Message>) -> Result<Self, String> {
        let (ready, started) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("orbit-backend".into())
            .spawn(move || {
                run(vault, &messages, ready);
                let _ = messages.try_send(Message::Stopped);
            })
            .map_err(|e| e.to_string())?;
        let (client, app) = started
            .recv_timeout(START_TIMEOUT)
            .map_err(|e| format!("Orbit's background service could not start: {e}"))??;
        Ok(Self {
            client,
            app,
            thread: Some(thread),
        })
    }

    pub fn shutdown(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        self.app.lifetime.cancel();
        let close = UserEvent::CloseWindow(self.client.window);
        let _ = self.client.proxy.send_event(close);
        let _ = thread.join();
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

type Ready = mpsc::SyncSender<Result<(Client, Arc<App>), String>>;

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("orbit-worker")
        .build()
        .map_err(|e| e.to_string())
}

fn spawn_ticker(runtime: &tokio::runtime::Runtime, app: Arc<App>) {
    runtime.spawn(async move {
        let mut every = tokio::time::interval(Duration::from_secs(WATCH_SECS));
        loop {
            tokio::select! { _ = every.tick() => {}, _ = app.lifetime.cancelled() => break }
            app.watch();
            app.tick_backups();
            app.flush_activity();
        }
    });
}

fn run(vault: Vault, messages: &async_channel::Sender<Message>, ready: Ready) {
    let mut builder = EventLoopBuilder::<UserEvent>::with_user_event();
    builder.with_any_thread(true);
    let mut events = builder.build();
    let proxy = events.create_proxy();
    let window = match WindowBuilder::new().with_visible(false).build(&events) {
        Ok(window) => window,
        Err(e) => return drop(ready.send(Err(e.to_string()))),
    };
    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(e) => return drop(ready.send(Err(e))),
    };
    let guard = runtime.enter();
    let app = App::new(vault, proxy.clone(), false);
    let mut shell = Shell::new(app.clone(), runtime.handle().clone(), proxy.clone());
    let sink = messages.clone();
    shell.attach_dashboard(
        window.id(),
        Box::new(move |json| {
            if let Some(message) = parse(json) {
                let _ = sink.try_send(message);
            }
        }),
    );
    let client = Client {
        proxy,
        window: window.id(),
        calls: Calls::default(),
        next: Arc::new(AtomicU64::new(1)),
    };
    if ready.send(Ok((client.clone(), app.clone()))).is_err() {
        return;
    }
    spawn_ticker(&runtime, app.clone());
    if let Err(error) = app.apply_settings() {
        app.log(&error, "error");
    }
    app.notify();
    let own = window.id();
    events.run_return(|event, target, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::CloseWindow(id)) if id == own => *flow = ControlFlow::Exit,
            Event::UserEvent(UserEvent::Ipc(id, body)) if id == own => {
                let Ok(request) = body.parse::<u64>() else {
                    return;
                };
                let call = lock(&client.calls).remove(&request);
                match call {
                    Some(Call::Dashboard(action, payload)) => {
                        shell.dashboard_call(target, request.to_string(), action, payload);
                    }
                    Some(Call::Window(key, body)) => shell.window_call(target, key, &body),
                    Some(Call::WindowClosed(key)) => shell.window_closed(key),
                    None => {}
                }
            }
            Event::UserEvent(event) => shell.handle(target, event),
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => shell.close_window(window_id),
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Resized(_),
                ..
            } => shell.resized(window_id),
            _ => {}
        }
    });
    app.lifetime.cancel();
    drop((shell, window, guard));
    runtime.shutdown_timeout(STOP_TIMEOUT);
    let _ = app.save_vault();
    app.flush_activity();
}
