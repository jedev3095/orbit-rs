use super::{folder, kit::*, options};
use gpui::{prelude::*, *};
use gpui_component::{
    Root,
    input::{Input, InputEvent, InputState},
};
use uuid::Uuid;
use wry::{
    Rect, WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};
const TOP: f32 = 136.;
const START: &str = "http://orbitpreview.localhost/";
const HOME: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Start page</title>
<style>*{box-sizing:border-box}body{margin:0;display:grid;place-items:center;background:radial-gradient(ellipse at 50% 0,#1d3054,#101216 70%);height:100vh;color:#edf1fa;font:15px "Segoe UI";text-align:center}
h1{font-weight:600;font-size:32px;letter-spacing:-1px;margin:14px}p{color:#a4adc0;margin-bottom:32px}
a{color:white;background:#4278ef;border-radius:8px;padding:12px 22px;text-decoration:none;display:inline-block;margin:4px}a+a{background:#292e38}a:hover{filter:brightness(1.2)}small{color:#88acff;letter-spacing:2px;font-weight:600}</style></head>
<body><main><small>ORBIT BROWSER</small><h1>Where to next?</h1>
<p>This sample profile is separate from your Orbit accounts.</p>
<a href="https://www.roblox.com/charts">Explore Roblox</a><a href="https://gpui.rs/">Visit GPUI</a></main></body></html>"#;
pub fn open(id: Uuid, user: String, cx: &mut App) {
    cx.open_window(options(cx, 1000., 700.), move |w, cx| {
        w.set_window_title(&format!("Orbit Browser — @{user}"));
        let view = cx.new(|cx| Browser::new(id, user, w, cx));
        cx.new(|cx| Root::new(view, w, cx))
    })
    .detach_and_log_err(cx);
}
fn bounds(w: &Window) -> Rect {
    let size = w.viewport_size();
    Rect {
        position: LogicalPosition::new(0., TOP as f64).into(),
        size: LogicalSize::new(
            f32::from(size.width) as f64,
            (f32::from(size.height) - TOP).max(1.) as f64,
        )
        .into(),
    }
}
fn address(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let url = url::Url::parse(&if text.contains("://") {
        text.to_string()
    } else {
        format!("https://{text}")
    })
    .ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.to_string())
}
struct Tab {
    id: usize,
    view: WebView,
    title: String,
    url: String,
}
enum Event {
    Title(usize, String),
    Url(usize, String),
    Open(usize, String),
}
struct Browser {
    tabs: Vec<Tab>,
    profile: WebContext,
    user: String,
    active: usize,
    next: usize,
    address: Entity<InputState>,
    editing: bool,
    send: async_channel::Sender<Event>,
    notice: String,
}
impl Browser {
    fn new(id: Uuid, user: String, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let (send, recv) = async_channel::unbounded();
        let address = cx.new(|cx| InputState::new(w, cx).placeholder("Enter an HTTPS address"));
        cx.subscribe_in(&address, w, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.editing = this
                    .tabs
                    .get(this.active)
                    .is_some_and(|t| this.address.read(cx).value().as_ref() != t.url.as_str());
            }
            if matches!(event, InputEvent::Blur) {
                this.editing = false;
            }
            if matches!(event, InputEvent::Focus) {
                if let Some(t) = this.tabs.get(this.active) {
                    let _ = t.view.focus_parent();
                }
            }
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.go(cx)
            }
        })
        .detach();
        cx.observe_window_bounds(w, |this, w, _| {
            for t in &this.tabs {
                let _ = t.view.set_bounds(bounds(w));
            }
        })
        .detach();
        cx.spawn_in(w, async move |this, cx| {
            while let Ok(event) = recv.recv().await {
                if this
                    .update_in(cx, |this, w, cx| this.event(event, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mut b = Self {
            tabs: vec![],
            profile: WebContext::new(Some(folder().join("Browser").join(id.simple().to_string()))),
            user,
            active: 0,
            next: 0,
            address,
            editing: false,
            send,
            notice: String::new(),
        };
        b.add(None, w, cx);
        b
    }
    fn event(&mut self, e: Event, w: &mut Window, cx: &mut Context<Self>) {
        match e {
            Event::Open(id, url) => {
                if !self.tabs.iter().any(|t| t.id == id) {
                    return;
                }
                if let Some(url) = address(&url) {
                    self.add(Some(url), w, cx)
                }
            }
            Event::Title(id, title) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.title = title;
                }
            }
            Event::Url(id, url) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.url = address(&url).unwrap_or_default();
                    if self.tabs[self.active].id == id && !self.editing {
                        self.sync(w, cx);
                    }
                }
            }
        }
        cx.notify();
    }
    fn sync(&self, w: &mut Window, cx: &mut Context<Self>) {
        let url = self.tabs[self.active].url.clone();
        self.address.update(cx, |s, cx| s.set_value(url, w, cx));
    }
    fn go(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        self.notice = match address(&self.address.read(cx).value()) {
            Some(u) => match t.view.load_url(&u) {
                Ok(_) => {
                    self.editing = false;
                    let _ = t.view.focus();
                    String::new()
                }
                Err(e) => e.to_string(),
            },
            None => "Enter a valid HTTPS address".into(),
        };
        cx.notify();
    }
    fn add(&mut self, url: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() >= 8 {
            self.notice = "Preview limit: 8 tabs".into();
            cx.notify();
            return;
        }
        let id = self.next;
        self.next += 1;
        let (a, b, c) = (self.send.clone(), self.send.clone(), self.send.clone());
        let builder = WebViewBuilder::new_with_web_context(&mut self.profile)
            .with_bounds(bounds(w))
            .with_custom_protocol("orbitpreview".into(), |_, _| {
                wry::http::Response::builder()
                    .header("Content-Type", "text/html; charset=utf-8")
                    .body(std::borrow::Cow::Borrowed(HOME.as_bytes()))
                    .unwrap()
            })
            .with_navigation_handler(|url| {
                url == START || url == "about:blank" || url.starts_with("https://")
            })
            .with_document_title_changed_handler(move |title| {
                let _ = a.try_send(Event::Title(id, title));
            })
            .with_on_page_load_handler(move |_, url| {
                let _ = b.try_send(Event::Url(id, url));
            })
            .with_new_window_req_handler(move |url, _| {
                let _ = c.try_send(Event::Open(id, url));
                wry::NewWindowResponse::Deny
            });
        let builder = if let Some(u) = url.as_ref() {
            builder.with_url(u)
        } else {
            builder.with_url(START)
        };
        match builder.build_as_child(&*w) {
            Ok(view) => {
                self.tabs.push(Tab {
                    id,
                    view,
                    title: "Start page".into(),
                    url: url.unwrap_or_default(),
                });
                self.switch(self.tabs.len() - 1, w, cx);
            }
            Err(e) => {
                self.notice = e.to_string();
                cx.notify();
            }
        }
    }
    fn switch(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        self.active = i;
        self.editing = false;
        self.notice.clear();
        for (ix, t) in self.tabs.iter().enumerate() {
            let _ = t.view.set_visible(ix == i);
        }
        self.sync(w, cx);
        cx.notify();
    }
    fn close(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() == 1 {
            w.remove_window();
            return;
        }
        self.tabs.remove(i);
        let next = if i < self.active {
            self.active - 1
        } else {
            self.active.min(self.tabs.len() - 1)
        };
        self.switch(next, w, cx);
    }
}
fn light_button(id: impl Into<ElementId>, title: &'static str) -> Stateful<Div> {
    row()
        .id(id)
        .flex_shrink_0()
        .justify_center()
        .h(px(28.))
        .px(px(10.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(0xc6cad1))
        .bg(rgb(0xffffff))
        .cursor_pointer()
        .hover(|s| s.border_color(rgb(0x91b6ee)))
        .child(text(title, 12., 0x1d2026))
}

impl Browser {
    fn tab_view(&self, i: usize, t: &Tab, cx: &mut Context<Self>) -> Div {
        let active = self.active == i;
        let title = text(t.title.clone(), 12., 0x263240)
            .id(("tab", i))
            .pl(px(7.))
            .flex_1()
            .min_w_0()
            .truncate()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, w, cx| this.switch(i, w, cx)));
        let close = row()
            .id(("close", i))
            .justify_center()
            .size(px(24.))
            .mr(px(2.))
            .rounded(px(3.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0xd4dae3)))
            .child(text("×", 15., 0x263240))
            .on_click(cx.listener(move |this, _, w, cx| this.close(i, w, cx)));
        row()
            .h_full()
            .w(px(200.))
            .min_w(px(90.))
            .flex_shrink(1.)
            .rounded_t(px(5.))
            .border_1()
            .border_b_0()
            .border_color(rgb(if active { 0xbcc4ce } else { 0xe0e4ea }))
            .bg(rgb(if active { 0xffffff } else { 0xe0e4ea }))
            .child(title)
            .child(close)
    }

    fn tab_row(&self, cx: &mut Context<Self>) -> Div {
        let tabs: Vec<Div> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| self.tab_view(i, t, cx))
            .collect();
        let strip = row()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .gap(px(2.))
            .px(px(4.))
            .pt(px(2.))
            .children(tabs);
        let add = row()
            .id("new-tab")
            .justify_center()
            .w(px(32.))
            .h_full()
            .cursor_pointer()
            .child(text("+", 21., 0x263240))
            .on_click(cx.listener(|this, _, w, cx| this.add(None, w, cx)));
        row()
            .h(px(32.))
            .bg(rgb(0xe0e4ea))
            .border_b_1()
            .border_color(rgb(0xbcc4ce))
            .child(strip)
            .child(add)
    }

    fn navigate(&mut self, action: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        self.editing = false;
        let result = match action {
            0 => tab.view.go_back(),
            1 => tab.view.go_forward(),
            _ => tab.view.reload(),
        };
        self.notice = result.err().map(|e| e.to_string()).unwrap_or_default();
        cx.notify();
    }

    fn address_field(&self, cx: &mut Context<Self>) -> Div {
        row()
            .flex_1()
            .min_w_0()
            .h(px(28.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(0xb8c0cc))
            .bg(rgb(0xffffff))
            .text_size(px(12.))
            .text_color(rgb(0x182333))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    if let Some(t) = this.tabs.get(this.active) {
                        let _ = t.view.focus_parent();
                    }
                }),
            )
            .child(Input::new(&self.address).appearance(false))
    }

    fn navigation_row(&self, cx: &mut Context<Self>) -> Div {
        let mut bar = row().h(px(36.)).px(px(8.)).gap(px(6.)).bg(rgb(0xeef0f2));
        for (i, label) in ["←", "→", "Reload"].into_iter().enumerate() {
            bar = bar.child(
                light_button(("nav", i), label)
                    .on_click(cx.listener(move |this, _, _, cx| this.navigate(i, cx))),
            );
        }
        bar.child(self.address_field(cx))
            .child(light_button("go", "Go").on_click(cx.listener(|this, _, _, cx| this.go(cx))))
    }

    fn action_row(&self) -> Div {
        let disabled = |label: &'static str, fill: u32, ink: u32| {
            row()
                .h(px(28.))
                .px(px(10.))
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(if fill == 0xffffff { 0xc6cad1 } else { fill }))
                .bg(rgb(fill))
                .opacity(0.5)
                .child(text(label, 12., ink))
        };
        row()
            .h(px(36.))
            .px(px(8.))
            .gap(px(6.))
            .bg(rgb(0xeef0f2))
            .child(disabled("Saved logins", 0xffffff, 0x1d2026))
            .child(disabled("Use this account", 0x2f6fd6, 0xffffff))
    }

    fn detail_row(&self) -> Div {
        let (message, fill, ink) = if self.notice.is_empty() {
            let message = format!("@{} · sample profile, not signed in to Roblox", self.user);
            (message, 0xebf0f8, 0x233041)
        } else {
            (self.notice.clone(), 0xffebeb, 0x732323)
        };
        row()
            .h(px(32.))
            .px(px(10.))
            .bg(rgb(fill))
            .child(text(message, 11., ink).truncate())
    }
}

impl Render for Browser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        col()
            .size_full()
            .bg(rgb(0xeef0f2))
            .font_family("Segoe UI")
            .child(self.tab_row(cx))
            .child(self.navigation_row(cx))
            .child(self.action_row())
            .child(self.detail_row())
    }
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn normalizes_public_addresses_and_rejects_non_web_schemes() {
        assert_eq!(address(" gpui.rs ").as_deref(), Some("https://gpui.rs/"));
        assert_eq!(
            address("https://example.com/a?b=2").as_deref(),
            Some("https://example.com/a?b=2")
        );
        for value in [
            "",
            "http://example.com",
            "file:///test",
            "javascript:alert(1)",
            "https://name@example.com/",
        ] {
            assert!(address(value).is_none(), "{value}");
        }
    }
}
