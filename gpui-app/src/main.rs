#![windows_subsystem = "windows"]
// Shared with the WebView app; the preview only uses part of each module.
#[allow(dead_code)]
#[path = "../../src/crypto.rs"]
mod crypto;
#[allow(dead_code)]
#[path = "../../src/groups.rs"]
mod groups;
#[allow(dead_code)]
#[path = "../../src/limits.rs"]
mod limits;
#[allow(dead_code)]
#[path = "../../src/models.rs"]
mod models;
#[allow(dead_code)]
#[path = "../../src/vault.rs"]
mod vault;
mod app {
    pub type Res<T> = Result<T, String>;
}
mod assets;
mod browser;
mod kit;
mod store;
mod ui;

use gpui::{prelude::*, *};
use gpui_component::{Root, Theme, ThemeMode};
use std::path::PathBuf;

fn folder() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Orbit-GPUI-Preview")
}

fn options(cx: &App, width: f32, height: f32) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(width), px(height)),
            cx,
        ))),
        window_min_size: Some(size(px(920.), px(610.))),
        ..Default::default()
    }
}

fn quit_with_last_window(cx: &mut App) {
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit()
        }
    })
    .detach();
}

fn open_dashboard(store: store::Store, cx: &mut App) {
    cx.open_window(options(cx, 1110., 730.), move |w, cx| {
        w.set_window_title("Orbit — GPUI Preview");
        let view = cx.new(|cx| ui::Dashboard::new(store, w, cx));
        cx.new(|cx| Root::new(view, w, cx))
    })
    .detach_and_log_err(cx);
}

fn main() {
    // Wry hosts a child HWND. Configure composition before starting any threads.
    unsafe {
        std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "true");
    }
    let store =
        store::Store::open(&folder()).expect("Unable to load the isolated Orbit preview vault");
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            quit_with_last_window(cx);
            open_dashboard(store, cx);
            cx.activate(true);
        });
}
