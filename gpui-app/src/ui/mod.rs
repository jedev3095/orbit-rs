//! Dashboard window: header, page switching and shared actions.
mod accounts;
mod modals;
mod pages;
mod settings;

use crate::{browser, kit::*, models::Settings, store::Store};
use gpui::{prelude::*, *};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use modals::Modal;
use std::time::Duration;
use uuid::Uuid;

const NOT_YET: &str = "This isn't connected in the GPUI preview yet.";
const TOAST_TIME: Duration = Duration::from_secs(4);

type Pick = fn(&mut Dashboard, usize);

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

impl Inputs {
    fn new(s: &Settings, w: &mut Window, cx: &mut App) -> Self {
        let mut line = |hint, value: String| line_input(hint, value, w, cx);
        Self {
            search: line("Search accounts", String::new()),
            place: line("e.g. 4924922222", String::new()),
            job: line("Find a specific server", String::new()),
            place_query: line(
                "Search experiences, e.g. Natural Disaster Survival",
                String::new(),
            ),
            port: line("", s.api_port.to_string()),
            delay: line("", s.launch_delay.to_string()),
            command: cx.new(|cx| {
                TextareaState::new(w, cx).placeholder("Enter a command for your connected clients")
            }),
        }
    }
}

pub struct Dashboard {
    store: Store,
    page: Page,
    inputs: Inputs,
    draft: Settings,
    launch_mode: usize,
    menu: Option<Menu>,
    modal: Option<Modal>,
    activity: Vec<(String, String)>,
    toast: Option<SharedString>,
    // Replacing or dropping the task cancels the previous dismissal timer.
    toast_timer: Option<Task<()>>,
}

impl Dashboard {
    pub fn new(store: Store, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let draft = store.data().settings.clone();
        let inputs = Inputs::new(&draft, w, cx);
        cx.subscribe(&inputs.search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify()
            }
        })
        .detach();
        Self {
            inputs,
            draft,
            store,
            page: Page::Accounts,
            launch_mode: 0,
            menu: None,
            modal: None,
            activity: Vec::new(),
            toast: None,
            toast_timer: None,
        }
    }

    fn accent(&self) -> Accent {
        Accent::named(&self.store.data().settings.accent)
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

    fn log(&mut self, message: impl Into<String>) {
        let time = chrono::Local::now().format("%H:%M:%S").to_string();
        self.activity.insert(0, (time, message.into()));
        self.activity.truncate(200);
    }

    fn unavailable(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(|this, _, _, cx| this.say(NOT_YET, cx))
    }

    fn open_browser(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if let Some(a) = self.store.account(id) {
            browser::open(a.id, a.username.clone(), cx);
        }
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

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let nav = row()
            .h_full()
            .gap(px(32.))
            .child(self.nav_item(Page::Accounts, "Accounts", cx))
            .child(self.nav_item(Page::Places, "Places", cx))
            .child(self.nav_item(Page::Control, "Account control", cx))
            .child(self.nav_item(Page::Activity, "Activity", cx))
            .child(self.nav_item(Page::Settings, "Settings", cx));
        let idle = row()
            .gap(px(7.))
            .child(dot(MUTED))
            .child(text("Idle", 12., MUTED));
        row()
            .h(px(54.))
            .flex_shrink_0()
            .px(px(20.))
            .gap(px(32.))
            .bg(rgb(SURFACE))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(strong("orbit", 20., INK))
            .child(nav)
            .child(div().flex_1())
            .child(text("Sample data", 12., SUBTLE))
            .child(idle)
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

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        col()
            .relative()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .font_family("Segoe UI")
            .child(self.header(cx))
            .child(self.page_view(cx))
            .children(self.toast_view())
            .children(self.modal_view(cx))
    }
}
