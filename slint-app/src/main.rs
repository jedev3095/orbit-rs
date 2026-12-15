// the snail is approaching
#![windows_subsystem = "windows"]
#![allow(dead_code)]
#[path = "../../src/app.rs"]
mod app;
#[path = "../../src/assets.rs"]
mod assets;
#[path = "../../src/autofill.rs"]
mod autofill;
#[path = "../../src/backups.rs"]
mod backups;
#[path = "../../src/control.rs"]
mod control;
#[path = "../../src/creds.rs"]
mod creds;
#[path = "../../src/crypto.rs"]
mod crypto;
#[path = "../../src/csv.rs"]
mod csv;
#[path = "../../src/groups.rs"]
mod groups;
#[path = "../../src/launch.rs"]
mod launch;
#[path = "../../src/legacy.rs"]
mod legacy;
#[path = "../../src/limits.rs"]
mod limits;
#[path = "../../src/models.rs"]
mod models;
#[path = "../../src/platform.rs"]
mod platform;
#[path = "../../src/quick.rs"]
mod quick;
#[path = "../../src/refresh.rs"]
mod refresh;
#[path = "../../src/roblox.rs"]
mod roblox;
#[path = "../../src/vault.rs"]
mod vault;

mod bridge;
mod forms;
mod frontend;
#[cfg(test)]
#[path = "../../src/tests.rs"]
mod shared_tests;
mod state;
mod ui;
mod verify;
use slint::ComponentHandle;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, SetLastError, WIN32_ERROR,
        },
        System::Threading::CreateMutexW,
    },
    core::PCWSTR,
};
slint::include_modules!();

struct Instance(HANDLE);
impl Instance {
    fn acquire(verification: bool) -> Result<Self, String> {
        let name = if verification {
            format!("Accounts.Slint.Verify.{}", std::process::id())
        } else {
            format!(
                "Orbit.AccountManager.{}",
                std::env::var("USERNAME").unwrap_or_default()
            )
        };
        let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            SetLastError(WIN32_ERROR(0));
            let handle =
                CreateMutexW(None, true, PCWSTR(name.as_ptr())).map_err(|e| e.to_string())?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return Err("Another account-manager version is open. Close the WebView or Slint version before opening this one so both versions cannot write to the shared vault.".into());
            }
            Ok(Self(handle))
        }
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ORBIT_DATA_DIR") {
        return dir.into();
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Orbit")
}
fn load_vault(path: &std::path::Path) -> Result<vault::Vault, String> {
    let mut vault = vault::Vault::new(path);
    match vault.load() {
        Ok(()) => Ok(vault),
        Err(error) => {
            let answer=rfd::MessageDialog::new().set_title("Account vault recovery").set_level(rfd::MessageLevel::Error).set_description(format!("{error}\n\nRestore the previous encrypted backup? The unreadable file will be kept." )).set_buttons(rfd::MessageButtons::YesNo).show();
            if answer != rfd::MessageDialogResult::Yes {
                return Err("The vault was not opened. No replacement vault was created.".into());
            }
            vault.restore_previous()?;
            Ok(vault)
        }
    }
}
fn argument(name: &str) -> Option<String> {
    let args: Vec<_> = std::env::args().collect();
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}
fn run() -> Result<(), String> {
    let verification = std::env::args().any(|arg| arg == "--verify");
    let _instance = Instance::acquire(verification)?;
    let directory = if verification {
        std::env::temp_dir().join(format!(
            "accounts-slint-verify-{}",
            uuid::Uuid::new_v4().simple()
        ))
    } else {
        data_dir()
    };
    let vault = if verification {
        verify::vault(&directory)?
    } else {
        load_vault(&directory)?
    };
    let renderer = argument("--renderer").unwrap_or_else(|| "skia-software".into());
    if !matches!(renderer.as_str(), "software" | "skia-software") {
        return Err("Use --renderer skia-software (default) or --renderer software.".into());
    }
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name(renderer)
        .select()
        .map_err(|e| e.to_string())?;
    let window = NativeWindow::new().map_err(|e| e.to_string())?;
    let state = Arc::new(Mutex::new(state::State::default()));
    frontend::bind(&window, &state);
    let weak = Arc::new(Mutex::new(window.as_weak()));
    let incoming = state.clone();
    let sink = Arc::new(move |message: serde_json::Value| {
        let weak = weak.lock().unwrap().clone();
        let incoming = incoming.clone();
        let _ = weak.upgrade_in_event_loop(move |window| {
            frontend::message(&window, &mut incoming.lock().unwrap(), message);
        });
    });
    let mut host = bridge::Host::start(vault, verification, sink)?;
    {
        let mut state = state.lock().unwrap();
        state.client = Some(host.client.clone());
        frontend::message(
            &window,
            &mut state,
            serde_json::json!({"type":"state","data":host.app.state()}),
        );
    }
    let _verification_timer = if verification {
        Some(verify::start(
            &window,
            state.clone(),
            host.app.clone(),
            host.client.clone(),
            argument("--report").map(PathBuf::from),
            argument("--snapshot").map(PathBuf::from),
        ))
    } else {
        None
    };
    window.run().map_err(|e| e.to_string())?;
    host.shutdown();
    if verification {
        let temp = std::env::temp_dir()
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if let Ok(path) = directory.canonicalize() {
            if path.starts_with(&temp)
                && path
                    .file_name()
                    .is_some_and(|v| v.to_string_lossy().starts_with("accounts-slint-verify-"))
            {
                let _ = std::fs::remove_dir_all(path);
            }
        }
    }
    if _verification_timer
        .as_ref()
        .is_some_and(|(_, outcome)| outcome.get() != Some(true))
    {
        std::process::exit(1);
    }
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        if std::env::args().any(|arg| arg == "--verify") {
            if let Some(path) = argument("--report") {
                let _ = std::fs::write(
                    path,
                    serde_json::json!({"passed":false,"error":error}).to_string(),
                );
            }
            std::process::exit(1);
        }
        rfd::MessageDialog::new()
            .set_title("Accounts / Slint")
            .set_level(rfd::MessageLevel::Error)
            .set_description(error)
            .show();
    }
}
