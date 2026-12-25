#![windows_subsystem = "windows"]
#![allow(dead_code)]

mod app;
mod assets;
mod autofill;
mod backups;
mod control;
mod creds;
mod crypto;
mod csv;
mod groups;
mod launch;
mod legacy;
mod limits;
mod models;
mod platform;
mod quick;
mod refresh;
mod roblox;
#[cfg(test)]
mod tests;
mod ui;
mod vault;

use app::{App, UserEvent};
use limits::WATCH_SECS;
use std::time::Duration;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use vault::Vault;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{PCWSTR, w};

fn data_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("ORBIT_DATA_DIR") {
        return std::path::PathBuf::from(dir);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Orbit")
}

fn single_instance() -> bool {
    let name: Vec<u16> = format!(
        "Orbit.AccountManager.{}\0",
        std::env::var("USERNAME").unwrap_or_default()
    )
    .encode_utf16()
    .collect();
    unsafe {
        // A failure (such as an elevated copy owning the name) must not let a second one run.
        let made = CreateMutexW(None, true, PCWSTR(name.as_ptr())).is_ok();
        made && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

fn open_vault() -> Option<Vault> {
    let mut vault = Vault::new(&data_dir());
    let Err(first) = vault.load() else {
        return Some(vault);
    };
    let ask = rfd::MessageDialog::new().set_title("Orbit").set_level(rfd::MessageLevel::Error)
        .set_description(format!("{first}\n\nRestore the previous vault backup now? The unreadable file is kept next to it."))
        .set_buttons(rfd::MessageButtons::YesNo).show();
    if ask != rfd::MessageDialogResult::Yes {
        return None;
    }
    match vault.restore_previous() {
        Ok(()) => Some(vault),
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title("Orbit")
                .set_description(format!("Recovery failed: {e}"))
                .show();
            None
        }
    }
}

fn main() {
    let _ = w!("");
    if !single_instance() {
        rfd::MessageDialog::new()
            .set_title("Orbit")
            .set_description("Orbit is already open.")
            .show();
        return;
    }
    let Some(vault) = open_vault() else { return };
    let rt = tokio::runtime::Runtime::new().expect("runtime");
    let _guard = rt.enter();
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let app = App::new(vault, proxy.clone(), false);
    let mut shell = ui::Shell::new(app.clone(), rt.handle().clone(), proxy.clone());
    let ticker = app.clone();
    rt.spawn(async move {
        let mut every = tokio::time::interval(Duration::from_secs(WATCH_SECS));
        loop {
            tokio::select! { _ = every.tick() => {}, _ = ticker.lifetime.cancelled() => break }
            ticker.watch();
            ticker.tick_backups();
            ticker.flush_activity();
        }
    });
    let mut started = false;
    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(tao::event::StartCause::Init) if !started => {
                started = true;
                if let Err(e) = shell.open_main(target) {
                    rfd::MessageDialog::new()
                        .set_title("Orbit")
                        .set_description(format!(
                            "Orbit needs Microsoft Edge WebView2 Runtime.\n\n{e}"
                        ))
                        .show();
                    *flow = ControlFlow::Exit;
                    return;
                }
                if let Err(e) = app.apply_settings() {
                    app.log(&e, "error");
                }
            }
            Event::UserEvent(e) => shell.handle(target, e),
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if shell.is_main(window_id) {
                    app.lifetime.cancel();
                    let _ = app.save_vault();
                    app.flush_activity();
                    *flow = ControlFlow::Exit;
                } else {
                    shell.close_window(window_id);
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Resized(_),
                ..
            } => shell.resized(window_id),
            _ => {}
        }
    });
}
