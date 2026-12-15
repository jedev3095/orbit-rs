#![windows_subsystem = "windows"]
// Backend modules are shared with the WebView app, which is their main user.
#[allow(dead_code)]
#[path = "../../src/app.rs"]
mod app;
#[path = "../../src/assets.rs"]
mod assets;
#[path = "../../src/autofill.rs"]
mod autofill;
#[allow(dead_code)]
#[path = "../../src/backups.rs"]
mod backups;
#[allow(dead_code)]
#[path = "../../src/control.rs"]
mod control;
#[allow(dead_code)]
#[path = "../../src/creds.rs"]
mod creds;
#[allow(dead_code)]
#[path = "../../src/crypto.rs"]
mod crypto;
#[allow(dead_code)]
#[path = "../../src/csv.rs"]
mod csv;
#[allow(dead_code)]
#[path = "../../src/groups.rs"]
mod groups;
#[allow(dead_code)]
#[path = "../../src/ui.rs"]
mod host;
#[allow(dead_code)]
#[path = "../../src/launch.rs"]
mod launch;
#[allow(dead_code)]
#[path = "../../src/legacy.rs"]
mod legacy;
#[allow(dead_code)]
#[path = "../../src/limits.rs"]
mod limits;
#[allow(dead_code)]
#[path = "../../src/models.rs"]
mod models;
#[allow(dead_code)]
#[path = "../../src/platform.rs"]
mod platform;
#[allow(dead_code)]
#[path = "../../src/quick.rs"]
mod quick;
#[allow(dead_code)]
#[path = "../../src/refresh.rs"]
mod refresh;
#[allow(dead_code)]
#[path = "../../src/roblox.rs"]
mod roblox;
#[allow(dead_code)]
#[path = "../../src/vault.rs"]
mod vault;

mod backend;
#[cfg(test)]
mod backend_tests;
mod icons;
mod instance;
mod kit;
mod state;
mod ui;

use backend::Backend;
use gpui::{prelude::*, *};
use gpui_component::{Root, Theme, ThemeMode};
use std::{cell::RefCell, rc::Rc};

fn options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1110.), px(730.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(920.), px(610.))),
        ..Default::default()
    }
}

/// Stops the backend (final save included) before the process exits.
fn quit_with_dashboard(backend: Rc<RefCell<Backend>>, cx: &mut App) {
    cx.on_window_closed(move |cx, _| {
        if cx.windows().is_empty() {
            backend.borrow_mut().shutdown();
            cx.quit()
        }
    })
    .detach();
}

fn open_dashboard(
    client: backend::Client,
    messages: async_channel::Receiver<backend::Message>,
    real: bool,
    cx: &mut App,
) {
    cx.open_window(options(cx), move |w, cx| {
        w.set_window_title(if real {
            "Orbit — GPUI"
        } else {
            "Orbit — GPUI Preview"
        });
        let view = cx.new(|cx| ui::Dashboard::new(client, messages, real, w, cx));
        cx.new(|cx| Root::new(view, w, cx))
    })
    .detach_and_log_err(cx);
}

fn run() -> Result<(), String> {
    let location = instance::Location::from_environment(std::env::args())?;
    let _lock = location.lock()?;
    let Some(vault) = location.open_vault()? else {
        return Ok(());
    };
    let (send, messages) = async_channel::unbounded();
    let backend = Rc::new(RefCell::new(Backend::start(vault, send)?));
    let client = backend.borrow().client.clone();
    let real = location.real;
    let running = backend.clone();
    gpui_platform::application()
        .with_assets(icons::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            quit_with_dashboard(running, cx);
            open_dashboard(client, messages, real, cx);
            cx.activate(true);
        });
    backend.borrow_mut().shutdown();
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        rfd::MessageDialog::new()
            .set_title("Orbit — GPUI")
            .set_level(rfd::MessageLevel::Error)
            .set_description(error)
            .show();
    }
}
