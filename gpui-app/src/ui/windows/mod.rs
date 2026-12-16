//! Secondary windows the backend asks for: the password manager, import review
//! and Quick Login. The backend owns their logic; these only draw them and send
//! the same actions the WebView pages send.
mod passwords;
mod quick;
mod review;

use super::Dashboard;
use crate::{
    backend::{Client, WindowEventKind},
    kit::*,
};
use async_channel::{Receiver, Sender};
use gpui::{prelude::*, *};
use gpui_component::Root;
use serde_json::Value;
use std::{collections::HashMap, time::Duration};

const TOAST_TIME: Duration = Duration::from_secs(5);

pub(super) enum Event {
    Message(Value),
    Focus,
}

/// Open windows by backend key. Dropping a sender tells its window to close.
#[derive(Default)]
pub(super) struct Windows(HashMap<u64, Sender<Event>>);

impl Dashboard {
    pub(super) fn window_event(
        &mut self,
        key: u64,
        event: WindowEventKind,
        cx: &mut Context<Self>,
    ) {
        let forward = match event {
            WindowEventKind::Open { page, title } => {
                let (send, events) = async_channel::unbounded();
                self.windows.0.insert(key, send);
                let port = Port::new(self.client.clone(), key);
                return open(page, title, port, events, self.accent(), cx);
            }
            WindowEventKind::Closed => {
                self.windows.0.remove(&key);
                return;
            }
            WindowEventKind::Message(message) => Event::Message(message),
            WindowEventKind::Focus => Event::Focus,
        };
        if let Some(window) = self.windows.0.get(&key) {
            let _ = window.try_send(forward);
        }
    }
}

/// One window's line to the backend. Replies are matched to the action that
/// caused them, and an action still in flight is not sent twice.
struct Port {
    client: Client,
    key: u64,
    pending: HashMap<String, &'static str>,
}

enum Incoming {
    Reply(&'static str, Result<Value, String>),
    Push(Value),
}

impl Port {
    fn new(client: Client, key: u64) -> Self {
        Self {
            client,
            key,
            pending: HashMap::new(),
        }
    }

    fn call(&mut self, action: &'static str, payload: Value) -> Result<(), String> {
        if self.pending.values().any(|running| *running == action) {
            return Err("That is still running. Give it a moment.".into());
        }
        let id = self.client.window_call(self.key, action, payload)?;
        self.pending.insert(id.to_string(), action);
        Ok(())
    }

    fn read(&mut self, mut message: Value) -> Option<Incoming> {
        if message["type"] != "result" {
            return Some(Incoming::Push(message));
        }
        let action = self.pending.remove(message["id"].as_str()?)?;
        let result = if message["ok"].as_bool()? {
            Ok(message["data"].take())
        } else {
            Err(message["error"]
                .as_str()
                .unwrap_or("Request failed.")
                .into())
        };
        Some(Incoming::Reply(action, result))
    }
}

trait Page: Render + Sized {
    fn receive(&mut self, incoming: Incoming, w: &mut Window, cx: &mut Context<Self>);
    fn port(&mut self) -> &mut Port;
}

fn listen<V: Page>(events: Receiver<Event>, w: &mut Window, cx: &mut Context<V>) -> Task<()> {
    cx.spawn_in(w, async move |this, cx| {
        while let Ok(event) = events.recv().await {
            let handled = this.update_in(cx, |this, w, cx| match event {
                Event::Focus => w.activate_window(),
                Event::Message(message) => {
                    if let Some(incoming) = this.port().read(message) {
                        this.receive(incoming, w, cx);
                        cx.notify();
                    }
                }
            });
            if handled.is_err() {
                return;
            }
        }
        // The backend closed this window.
        let _ = this.update_in(cx, |_, w, _| w.remove_window());
    })
}

#[derive(Default)]
struct Toast {
    message: Option<SharedString>,
    // Replacing or dropping the task cancels the previous dismissal.
    timer: Option<Task<()>>,
}

impl Toast {
    fn say<V: 'static>(
        &mut self,
        message: impl Into<SharedString>,
        of: fn(&mut V) -> &mut Toast,
        cx: &mut Context<V>,
    ) {
        self.message = Some(message.into());
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_TIME).await;
            let _ = this.update(cx, |this, cx| {
                of(this).message = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn view(&self) -> Option<Div> {
        let card = div()
            .max_w(px(560.))
            .px(px(14.))
            .py(px(9.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(SURFACE))
            .child(text(self.message.clone()?, 12., INK));
        let place = row().absolute().left_0().right_0().bottom(px(16.));
        Some(place.justify_center().child(card))
    }
}

fn page_root() -> Div {
    col()
        .relative()
        .size_full()
        .bg(rgb(BG))
        .text_color(rgb(INK))
        .font_family("Segoe UI")
}

fn options(width: f32, height: f32, min: (f32, f32), cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(min.0), px(min.1))),
        ..Default::default()
    }
}

fn window_of<V: Render>(
    options: WindowOptions,
    title: String,
    port: Port,
    build: impl FnOnce(Port, &mut Window, &mut Context<V>) -> V + 'static,
    cx: &mut App,
) {
    cx.open_window(options, move |w, cx| {
        w.set_window_title(&title);
        let (client, key) = (port.client.clone(), port.key);
        w.on_window_should_close(cx, move |_, _| {
            client.window_closed(key);
            true
        });
        let view = cx.new(|cx| build(port, w, cx));
        cx.new(|cx| Root::new(view, w, cx))
    })
    .detach_and_log_err(cx);
}

fn open(
    page: String,
    title: String,
    port: Port,
    events: Receiver<Event>,
    accent: Accent,
    cx: &mut App,
) {
    match page.as_str() {
        "pm.html" => {
            let size = options(850., 590., (680., 440.), cx);
            let build = move |port, w: &mut Window, cx: &mut Context<_>| {
                passwords::Passwords::new(port, events, accent, w, cx)
            };
            window_of(size, title, port, build, cx)
        }
        "review.html" => {
            let size = options(1000., 570., (760., 440.), cx);
            let build = move |port, w: &mut Window, cx: &mut Context<_>| {
                review::Review::new(port, events, accent, w, cx)
            };
            window_of(size, title, port, build, cx)
        }
        "quick.html" => {
            let size = options(510., 320., (510., 320.), cx);
            let build = move |port, w: &mut Window, cx: &mut Context<_>| {
                quick::Quick::new(port, events, accent, w, cx)
            };
            window_of(size, title, port, build, cx)
        }
        _ => port.client.window_closed(port.key),
    }
}
