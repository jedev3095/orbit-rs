//! Dashboard window: shared state, request plumbing, header and page switching.
//! All data comes from backend snapshots; all changes go through backend actions.
mod accounts;
mod actions;
mod modals;
mod pages;
mod places;
mod settings;
mod table_scroll;
mod windows;

use crate::{
    backend::{Client, Message},
    kit::*,
    state::{Settings, Snapshot, View},
};
use gpui::{prelude::*, *};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use modals::Modal;
use places::PlaceSearch;
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};
use uuid::Uuid;

const TOAST_TIME: Duration = Duration::from_secs(5);

type Pick = fn(&mut Dashboard, usize);
type Done = Box<dyn FnOnce(&mut Dashboard, Result<Value, String>, &mut Context<Dashboard>)>;

struct Pending {
    action: &'static str,
    done: Done,
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Accounts,
    Places,
    Control,
    Activity,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum Menu {
    Sort,
    LaunchMode,
    Accent,
    RelaunchMode,
    Tool,
}

struct Inputs {
    search: Entity<InputState>,
    place: Entity<InputState>,
    job: Entity<InputState>,
    place_query: Entity<InputState>,
    port: Entity<InputState>,
    delay: Entity<InputState>,
    command: Entity<TextareaState>,
}

fn line_input(
    placeholder: &'static str,
    value: String,
    w: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(w, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

fn secret_input(w: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| InputState::new(w, cx).masked(true))
}

fn set_text(input: &Entity<InputState>, value: String, w: &mut Window, cx: &mut App) {
    input.update(cx, |s, cx| s.set_value(value, w, cx));
}

impl Inputs {
    fn new(w: &mut Window, cx: &mut App) -> Self {
        let mut line = |hint| line_input(hint, String::new(), w, cx);
        Self {
            search: line("Search accounts"),
            place: line("e.g. 4924922222"),
            job: line("Find a specific server"),
            place_query: line("Search experiences, e.g. Natural Disaster Survival"),
            port: line(""),
            delay: line(""),
            command: cx.new(|cx| {
                TextareaState::new(w, cx).placeholder("Enter a command for your connected clients")
            }),
        }
    }
}

pub struct Dashboard {
    client: Client,
    real: bool,
    data: Snapshot,
    view: View,
    page: Page,
    inputs: Inputs,
    /// Unsaved Settings page values.
    draft: Settings,
    places: PlaceSearch,
    launch_mode: usize,
    menu: Option<Menu>,
    modal: Option<Modal>,
    next_modal: u64,
    pending: HashMap<u64, Pending>,
    windows: windows::Windows,
    table: table_scroll::TableScroll,
    toast: Option<SharedString>,
    // Replacing or dropping a task cancels it.
    toast_timer: Option<Task<()>>,
    _listener: Task<()>,
}

fn listen(
    messages: async_channel::Receiver<Message>,
    w: &mut Window,
    cx: &mut Context<Dashboard>,
) -> Task<()> {
    cx.spawn_in(w, async move |this, cx| {
        while let Ok(message) = messages.recv().await {
            let handled = this.update_in(cx, |this, w, cx| this.receive(message, w, cx));
            if handled.is_err() {
                break;
            }
        }
    })
}

impl Dashboard {
    pub fn new(
        client: Client,
        messages: async_channel::Receiver<Message>,
        real: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let inputs = Inputs::new(w, cx);
        cx.subscribe(&inputs.search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify()
            }
        })
        .detach();
        let mut this = Self {
            _listener: listen(messages, w, cx),
            client,
            real,
            inputs,
            data: Snapshot::default(),
            view: View::default(),
            page: Page::Accounts,
            draft: Settings::default(),
            places: PlaceSearch::default(),
            launch_mode: 0,
            menu: None,
            modal: None,
            next_modal: 0,
            pending: HashMap::new(),
            windows: windows::Windows::default(),
            table: table_scroll::TableScroll::default(),
            toast: None,
            toast_timer: None,
        };
        this.run("state", json!({}), cx);
        this
    }

    fn receive(&mut self, message: Message, w: &mut Window, cx: &mut Context<Self>) {
        match message {
            Message::State(value) => self.apply_snapshot(value, w, cx),
            Message::AccountAccepted => self.say("Account added.", cx),
            Message::Window(key, event) => self.window_event(key, event, cx),
            Message::Stopped => self.say("Orbit's background service stopped. Restart Orbit.", cx),
            Message::Reply(id, result) => {
                let Some(pending) = self.pending.remove(&id) else {
                    return;
                };
                if pending.action == "state" {
                    if let Ok(value) = result {
                        return self.apply_snapshot(value, w, cx);
                    }
                }
                (pending.done)(self, result, cx);
                cx.notify();
            }
        }
    }

    fn apply_snapshot(&mut self, value: Value, w: &mut Window, cx: &mut Context<Self>) {
        let Ok(next) = serde_json::from_value::<Snapshot>(value) else {
            return self.say("Orbit returned data this window could not read.", cx);
        };
        let untouched = self.draft == self.data.settings && !self.settings_inputs_edited(cx);
        self.data = next;
        self.view.reconcile(&self.data);
        if untouched {
            self.reset_settings_draft(w, cx);
        }
        cx.notify();
    }

    /// Sends one action to the backend. A second copy of an action that is
    /// still running is refused, so a double click cannot repeat it.
    fn request(
        &mut self,
        action: &'static str,
        payload: Value,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static,
    ) -> bool {
        if self.pending.values().any(|p| p.action == action) {
            self.say("That is still running. Give it a moment.", cx);
            return false;
        }
        match self.client.call(action, payload) {
            Ok(id) => {
                let done: Done = Box::new(done);
                self.pending.insert(id, Pending { action, done });
                cx.notify();
                true
            }
            Err(message) => {
                self.say(message, cx);
                false
            }
        }
    }

    /// Sends an action whose only interesting reply is a failure.
    fn run(&mut self, action: &'static str, payload: Value, cx: &mut Context<Self>) {
        self.request(action, payload, cx, |this, result, cx| {
            if let Err(message) = result {
                this.say(message, cx);
            }
        });
    }

    fn accent(&self) -> Accent {
        Accent::named(&self.data.settings.accent)
    }

    fn say(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast = Some(message.into());
        self.toast_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_TIME).await;
            let _ = this.update(cx, |this, cx| {
                this.toast = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.menu = None;
        cx.notify();
    }

    fn nav_item(&self, page: Page, label: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let active = self.page == page;
        let color = if active { 0xf2f3f5 } else { MUTED };
        row()
            .id(label)
            .relative()
            .h_full()
            .px(px(2.))
            .cursor_pointer()
            .child(if active {
                strong(label, 13., color)
            } else {
                text(label, 13., color)
            })
            .when(active, |el| {
                let bar = div().absolute().bottom_0().left_0().right_0().h(px(2.));
                el.child(bar.bg(rgb(self.accent().fill)))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
    }

    fn activity_label(&self) -> &'static str {
        if self.data.launching {
            "Launching"
        } else if !self.pending.is_empty() {
            "Working"
        } else {
            "Idle"
        }
    }

    fn header(&self, w: &Window, cx: &mut Context<Self>) -> Div {
        let nav = row()
            .h_full()
            .gap(px(32.))
            .child(self.nav_item(Page::Accounts, "Accounts", cx))
            .child(self.nav_item(Page::Places, "Places", cx))
            .child(self.nav_item(Page::Control, "Account control", cx))
            .child(self.nav_item(Page::Activity, "Activity", cx))
            .child(self.nav_item(Page::Settings, "Settings", cx));
        let status =
            row()
                .gap(px(7.))
                .child(dot(MUTED))
                .child(text(self.activity_label(), 12., MUTED));
        let brand = row()
            .h_full()
            .pl(px(20.))
            .window_control_area(WindowControlArea::Drag)
            .child(strong("orbit", 20., INK));
        // Everything right of the tabs, up to the window buttons, moves the window.
        let drag = row()
            .flex_1()
            .h_full()
            .justify_end()
            .gap(px(18.))
            .pr(px(14.))
            .window_control_area(WindowControlArea::Drag)
            .when(!self.real, |el| el.child(text("Preview data", 12., SUBTLE)))
            .child(status);
        row()
            .h(px(54.))
            .flex_shrink_0()
            .bg(rgb(SURFACE))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(brand)
            .child(
                div()
                    .w(px(32.))
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(nav)
            .child(drag)
            .child(window_buttons(w.is_maximized()))
    }

    fn select_box(
        &self,
        menu: Menu,
        options: &'static [&'static str],
        current: usize,
        height: f32,
        pick: Pick,
        cx: &mut Context<Self>,
    ) -> Div {
        let button = row()
            .id(options[0])
            .h(px(height))
            .w_full()
            .px(px(9.))
            .justify_between()
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(if menu == Menu::Sort { CONTROL } else { FIELD }))
            .cursor_pointer()
            .child(text(options[current], 12., INK))
            .child(icon("chevron", 13., INK))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.menu = (this.menu != Some(menu)).then_some(menu);
                cx.notify();
            }));
        div()
            .relative()
            .w_full()
            .child(button)
            .when(self.menu == Some(menu), |el| {
                el.child(deferred(self.options_list(options, height, pick, cx)).with_priority(1))
            })
    }

    fn options_list(
        &self,
        options: &'static [&'static str],
        top: f32,
        pick: Pick,
        cx: &mut Context<Self>,
    ) -> Div {
        let tint = self.accent().tint;
        let items = options.iter().enumerate().map(|(i, label)| {
            row()
                .id(*label)
                .h(px(28.))
                .px(px(7.))
                .rounded(px(3.))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(tint)))
                .child(text(*label, 12., INK).whitespace_nowrap())
                .on_click(cx.listener(move |this, _, _, cx| {
                    pick(this, i);
                    this.menu = None;
                    cx.notify();
                }))
        });
        col()
            .absolute()
            .top(px(top + 2.))
            .left_0()
            .min_w_full()
            .p(px(3.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(CONTROL))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.menu = None;
                cx.notify();
            }))
            .children(items.collect::<Vec<_>>())
    }

    fn toast_view(&self) -> Option<Div> {
        let message = self.toast.clone()?;
        let card = div()
            .max_w(px(620.))
            .px(px(14.))
            .py(px(9.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(SURFACE))
            .child(text(message, 12., INK));
        let place = row().absolute().left_0().right_0().bottom(px(52.));
        Some(place.justify_center().child(card))
    }

    fn page_view(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            Page::Accounts => self.accounts_page(cx).into_any_element(),
            Page::Places => self.places_page(cx).into_any_element(),
            Page::Control => self.control_page(cx).into_any_element(),
            Page::Activity => self.activity_page().into_any_element(),
            Page::Settings => self.settings_page(cx).into_any_element(),
        }
    }
}

fn window_button(glyph: &'static str, area: WindowControlArea, hover: u32) -> Div {
    row()
        .justify_center()
        .w(px(46.))
        .h_full()
        .occlude()
        .window_control_area(area)
        .hover(move |s| s.bg(rgb(hover)))
        .child(text(glyph, 10., INK).font_family("Segoe Fluent Icons"))
}

/// Minimise, maximise and close. Windows handles the clicks itself through the
/// control areas, which also keeps the Windows 11 snap layouts menu working.
fn window_buttons(maximized: bool) -> Div {
    let zoom = if maximized { "\u{e923}" } else { "\u{e922}" };
    row()
        .h_full()
        .flex_shrink_0()
        .child(window_button("\u{e921}", WindowControlArea::Min, 0x33373d))
        .child(window_button(zoom, WindowControlArea::Max, 0x33373d))
        .child(window_button(
            "\u{e8bb}",
            WindowControlArea::Close,
            0xc42b1c,
        ))
}

impl Render for Dashboard {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        col()
            .relative()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .font_family("Segoe UI")
            .child(self.header(w, cx))
            .child(self.page_view(cx))
            .children(self.modal_view(cx))
            .children(self.toast_view())
    }
}
