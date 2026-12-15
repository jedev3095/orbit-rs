//! Colors and small widgets matching the WebView app's relay.css.
use gpui::{prelude::*, *};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};

pub const BG: u32 = 0x181a1d;
pub const SURFACE: u32 = 0x202226;
pub const CONTROL: u32 = 0x292c31;
pub const FIELD: u32 = 0x1c1e22;
pub const LINE: u32 = 0x2f3237;
pub const BORDER: u32 = 0x36393f;
pub const EDGE: u32 = 0x7a828f;
pub const INK: u32 = 0xe3e5e8;
pub const MUTED: u32 = 0xa5a9b1;
pub const SUBTLE: u32 = 0x9298a3;
pub const HEAD: u32 = 0x1e2125;
pub const HEAD_INK: u32 = 0xb3b8c1;

#[derive(Clone, Copy)]
pub struct Accent {
    pub fill: u32,
    pub ink: u32,
    pub tint: u32,
    pub tint_edge: u32,
    pub row: u32,
}

impl Accent {
    pub fn named(name: &str) -> Self {
        if name == "violet" {
            Self {
                fill: 0xb6a7e8,
                ink: 0x241d3d,
                tint: 0x383349,
                tint_edge: 0x5b5178,
                row: 0x2b2936,
            }
        } else {
            Self {
                fill: 0x91b6ee,
                ink: 0x152338,
                tint: 0x283649,
                tint_edge: 0x405776,
                row: 0x242d3a,
            }
        }
    }
}

pub fn row() -> Div {
    div().flex().items_center()
}

pub fn col() -> Div {
    div().flex().flex_col()
}

pub fn text(value: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .line_height(px((size * 1.42).round()))
        .text_color(rgb(color))
        .child(value.into())
}

pub fn strong(value: impl Into<SharedString>, size: f32, color: u32) -> Div {
    text(value, size, color).font_weight(FontWeight::SEMIBOLD)
}

pub fn icon(name: &str, size: f32, color: u32) -> Svg {
    svg()
        .path(format!("orbit/{name}"))
        .size(px(size))
        .flex_shrink_0()
        .text_color(rgb(color))
}

pub enum Tone {
    Plain,
    Primary(Accent),
    Danger,
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    glyph: Option<&'static str>,
    tone: Tone,
) -> Stateful<Div> {
    let (fill, edge, ink) = match tone {
        Tone::Plain => (CONTROL, EDGE, INK),
        Tone::Primary(accent) => (accent.fill, accent.fill, accent.ink),
        Tone::Danger => (0x422629, 0x5d3236, 0xeea0a4),
    };
    row()
        .id(id)
        .flex_shrink_0()
        .justify_center()
        .gap(px(8.))
        .h(px(30.))
        .px(px(10.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(edge))
        .bg(rgb(fill))
        .cursor_pointer()
        .hover(|s| s.opacity(0.88))
        .when_some(glyph, |el, name| el.child(icon(name, 14., ink)))
        .child(text(label, 12., ink).font_weight(FontWeight::MEDIUM))
}

pub fn icon_button(id: impl Into<ElementId>, child: impl IntoElement) -> Stateful<Div> {
    row()
        .id(id)
        .justify_center()
        .size(px(28.))
        .flex_shrink_0()
        .rounded(px(4.))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(CONTROL)))
        .child(child)
}

fn frame() -> Div {
    row()
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(EDGE))
        .bg(rgb(FIELD))
}

pub fn input(state: &Entity<InputState>, height: f32) -> Div {
    frame()
        .h(px(height))
        .w_full()
        .min_w_0()
        .text_size(px(12.5))
        .child(Input::new(state).appearance(false).text_size(px(12.5)))
}

pub fn textarea(state: &Entity<TextareaState>, height: f32) -> Div {
    frame()
        .items_start()
        .h(px(height))
        .w_full()
        .text_size(px(12.5))
        .child(
            Textarea::new(state)
                .appearance(false)
                .text_size(px(12.5))
                .h(px(height - 2.)),
        )
}

pub fn field(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    col()
        .gap(px(5.))
        .w_full()
        .child(text(label, 12., MUTED))
        .child(control)
}

pub fn checkbox(checked: bool, accent: Accent) -> Div {
    row()
        .justify_center()
        .size(px(16.))
        .flex_shrink_0()
        .rounded(px(3.))
        .border_1()
        .border_color(rgb(if checked { accent.fill } else { EDGE }))
        .bg(rgb(if checked { accent.fill } else { 0x35383d }))
        .when(checked, |el| el.child(icon("check", 13., accent.ink)))
}

pub fn avatar(name: &str) -> Div {
    let initials: String = name.chars().take(2).flat_map(char::to_uppercase).collect();
    row()
        .justify_center()
        .size(px(24.))
        .flex_shrink_0()
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(0x444b57))
        .bg(rgb(0x2e343e))
        .child(text(initials, 11., 0xb5c5dc))
}

pub fn dot(color: u32) -> Div {
    div()
        .size(px(5.))
        .flex_shrink_0()
        .rounded_full()
        .bg(rgb(color))
}
