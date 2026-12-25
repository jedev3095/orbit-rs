//! Which data folder this run uses, and the lock that keeps two apps off it.
//! Preview data is the default; the real Orbit vault needs `--real-data`.
use crate::{models::*, vault::Vault};
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::CreateMutexW,
    },
    core::HSTRING,
};

pub struct Location {
    pub dir: PathBuf,
    pub real: bool,
}

fn local_app_data() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "Windows did not provide a local application data folder.".into())
}

fn same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

impl Location {
    pub fn from_environment(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let base = local_app_data()?;
        let real_dir = base.join("Orbit");
        let asked_for_real = args.skip(1).any(|arg| arg == "--real-data");
        let dir = match std::env::var_os("ORBIT_GPUI_DATA_DIR") {
            Some(dir) => PathBuf::from(dir),
            None if asked_for_real => real_dir.clone(),
            None => base.join("Orbit-GPUI-Preview"),
        };
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let real = same_folder(&dir, &real_dir);
        if real && !asked_for_real {
            return Err("Start with --real-data to open your real Orbit accounts.".into());
        }
        Ok(Self { dir, real })
    }

    pub fn lock(&self) -> Result<Lock, String> {
        let user = std::env::var("USERNAME").unwrap_or_default();
        // The real folder shares the WebView app's mutex, so only one of them
        // can have the vault open.
        let name = if self.real {
            format!("Orbit.AccountManager.{user}")
        } else {
            format!("Orbit.GPUI.Preview.{user}")
        };
        let name = HSTRING::from(name);
        let handle = unsafe { CreateMutexW(None, true, &name) };
        let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let lock = Lock(handle.map_err(|e| e.to_string())?);
        if taken {
            return Err(if self.real {
                "Orbit is already open. Close it first: two apps must not write to the same vault."
            } else {
                "The Orbit GPUI preview is already open."
            }
            .into());
        }
        Ok(lock)
    }

    /// `None` means the user declined to recover an unreadable vault.
    pub fn open_vault(&self) -> Result<Option<Vault>, String> {
        let mut vault = Vault::new(&self.dir);
        let fresh = !vault.file().exists();
        if let Err(error) = vault.load() {
            if !confirm_restore(&error) {
                return Ok(None);
            }
            vault
                .restore_previous()
                .map_err(|e| format!("Recovery failed: {e}"))?;
        } else if fresh && !self.real {
            vault.change(seed)?;
        }
        Ok(Some(vault))
    }
}

fn confirm_restore(error: &str) -> bool {
    let answer = rfd::MessageDialog::new()
        .set_title("Orbit")
        .set_level(rfd::MessageLevel::Error)
        .set_description(format!(
            "{error}\n\nRestore the previous vault backup now? The unreadable file is kept next to it."
        ))
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    answer == rfd::MessageDialogResult::Yes
}

pub struct Lock(HANDLE);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub fn seed(data: &mut Database) -> Result<(), String> {
    const GROUPS: [&str; 3] = ["Main", "Trading", "Testing"];
    const NAMES: [&str; 12] = [
        "Atlas", "Nova", "Cedar", "Juno", "Reef", "Comet", "Sora", "Echo", "Orion", "Flint",
        "Aspen", "Lyra",
    ];
    data.groups = GROUPS.map(str::to_owned).to_vec();
    for i in 0..120 {
        let name = NAMES[i % NAMES.len()];
        data.accounts.push(Account {
            user_id: 10001 + i as i64,
            username: format!("{}_{:03}", name.to_lowercase(), i + 1),
            display_name: format!("{} {:02}", name, i / NAMES.len() + 1),
            group: GROUPS[(i + i / 12) % 3].into(),
            ..Default::default()
        });
    }
    Ok(())
}
