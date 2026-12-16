//! Minimise, maximise and close buttons for the custom title bar.
//!
//! Windows handles the clicks through gpui's control areas. The highlight is
//! tracked here from the real cursor position: gpui hit-tests these areas
//! against the previous mouse position and gets no event when the cursor
//! leaves the window, so its own hover state lags, misses and sticks.
use crate::kit::*;
use gpui::{prelude::*, *};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::time::Duration;
use windows::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::ScreenToClient,
    UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, WindowFromPoint},
};

pub(super) const HEADER_HEIGHT: f32 = 54.;
const WIDTH: f32 = 46.;
const COUNT: usize = 3;
const FRAME: Duration = Duration::from_millis(8);

#[derive(Default)]
pub(super) struct Caption {
    hovered: Option<usize>,
    // Dropped with the dashboard, which cancels the tracking loop.
    _tracker: Option<Task<()>>,
}

fn native_handle(w: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(w).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// The button at a point in logical client coordinates, left to right.
fn button_at(x: f32, y: f32, window_width: f32) -> Option<usize> {
    let left = window_width - WIDTH * COUNT as f32;
    let inside = (0. ..HEADER_HEIGHT).contains(&y) && (left..window_width).contains(&x);
    inside.then(|| ((x - left) / WIDTH) as usize)
}

fn under_cursor(hwnd: HWND, w: &Window) -> Option<usize> {
    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point).ok()?;
        // The focused window also counts, because the Windows 11 snap layouts
        // menu opens over these buttons as a window of its own.
        let ours = WindowFromPoint(point) == hwnd || GetForegroundWindow() == hwnd;
        if !ours || !ScreenToClient(hwnd, &mut point).as_bool() {
            return None;
        }
    }
    let scale = w.scale_factor();
    let width = f32::from(w.viewport_size().width);
    button_at(point.x as f32 / scale, point.y as f32 / scale, width)
}

impl Caption {
    pub fn new<V: 'static>(
        of: fn(&mut V) -> &mut Caption,
        w: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let Some(hwnd) = native_handle(w) else {
            return Self::default();
        };
        let tracker = cx.spawn_in(w, async move |this, cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                let alive = this.update_in(cx, |this, w, cx| {
                    let now = under_cursor(hwnd, w);
                    if std::mem::replace(&mut of(this).hovered, now) != now {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        });
        Self {
            hovered: None,
            _tracker: Some(tracker),
        }
    }

    fn button(&self, index: usize, glyph: &'static str, area: WindowControlArea, lit: u32) -> Div {
        row()
            .justify_center()
            .w(px(WIDTH))
            .h_full()
            .occlude()
            .window_control_area(area)
            .when(self.hovered == Some(index), |el| el.bg(rgb(lit)))
            .child(text(glyph, 10., INK).font_family("Segoe Fluent Icons"))
    }

    pub fn view(&self, maximized: bool) -> Div {
        let zoom = if maximized { "\u{e923}" } else { "\u{e922}" };
        row()
            .h_full()
            .flex_shrink_0()
            .child(self.button(0, "\u{e921}", WindowControlArea::Min, 0x33373d))
            .child(self.button(1, zoom, WindowControlArea::Max, 0x33373d))
            .child(self.button(2, "\u{e8bb}", WindowControlArea::Close, 0xc42b1c))
    }
}

#[cfg(test)]
mod tests {
    use super::button_at;

    #[test]
    fn only_the_three_buttons_light_up() {
        assert_eq!(button_at(973., 30., 1110.), Some(0));
        assert_eq!(button_at(1041., 30., 1110.), Some(1));
        assert_eq!(button_at(1109., 0., 1110.), Some(2));
        assert_eq!(button_at(971., 30., 1110.), None);
        assert_eq!(button_at(1087., 54., 1110.), None);
        assert_eq!(button_at(1087., -1., 1110.), None);
    }
}
