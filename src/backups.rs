use crate::app::{App, Res};
use crate::creds;
use crate::crypto;
use crate::limits::*;
use crate::vault;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
struct Policy {
    id: String,
    folder: String,
    password: String,
    last_success: Option<DateTime<Utc>>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().simple().to_string(),
            folder: String::new(),
            password: String::new(),
            last_success: None,
        }
    }
}

pub struct Backups {
    file: PathBuf,
    policy: Option<Policy>,
    pub last_error: String,
    pub busy: bool,
    retry_after: Option<DateTime<Utc>>,
}

impl Backups {
    pub fn load(dir: &Path, demo: bool) -> Self {
        let file = dir.join("backup-policy.dat");
        let mut b = Self {
            file,
            policy: None,
            last_error: String::new(),
            busy: false,
            retry_after: None,
        };
        if demo || !b.file.exists() {
            return b;
        }
        let loaded = std::fs::read(&b.file)
            .ok()
            .and_then(|x| crypto::unprotect(&x, None).ok())
            .and_then(|x| serde_json::from_slice::<Policy>(&x).ok());
        match loaded {
            Some(p) => b.policy = Some(p),
            None => {
                b.last_error =
                    "Scheduled backups could not be unlocked. Configure them again.".into()
            }
        }
        b
    }

    pub fn state(&self) -> Value {
        json!({ "enabled": self.policy.is_some(), "lastSuccess": self.policy.as_ref().and_then(|p| p.last_success), "retention": BACKUP_KEEP, "intervalDays": 1, "busy": self.busy, "error": self.last_error })
    }

    fn save(&self, p: &Policy) -> Res<()> {
        let mut plain = serde_json::to_vec(p).map_err(|e| e.to_string())?;
        let sealed = crypto::protect(&plain, None);
        zeroize::Zeroize::zeroize(&mut plain);
        crypto::atomic_write(&self.file, &sealed?, false).map_err(|e| e.to_string())
    }

    pub fn configure(&mut self, folder: &str, password: &str) -> Res<()> {
        if password.chars().count() < MIN_PASSWORD_LEN {
            return Err("Use a backup password of at least 12 characters.".into());
        }
        let target = std::fs::canonicalize(folder)
            .map_err(|_| "Choose an existing backup folder.".to_string())?;
        if !target.is_dir() {
            return Err("Choose an existing backup folder.".into());
        }
        let next = Policy {
            folder: plain_path(&target.to_string_lossy()),
            password: password.into(),
            ..Policy::default()
        };
        self.save(&next)?;
        self.policy = Some(next);
        self.retry_after = None;
        self.last_error.clear();
        Ok(())
    }

    pub fn disable(&mut self) -> Res<()> {
        match std::fs::remove_file(&self.file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err("Scheduled backups could not be disabled. Try again.".into());
            }
            _ => {}
        }
        self.policy = None;
        self.last_error.clear();
        Ok(())
    }

    pub fn due(&self) -> bool {
        let Some(p) = &self.policy else { return false };
        if self.busy || self.retry_after.is_some_and(|t| Utc::now() < t) {
            return false;
        }
        p.last_success
            .is_none_or(|t| (Utc::now() - t).num_seconds() >= BACKUP_EVERY_SECS)
    }
}

/// Drops the verbatim prefix `canonicalize` adds, keeping network paths absolute.
fn plain_path(path: &str) -> String {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.trim_start_matches(r"\\?\").to_string(),
    }
}

fn prune(folder: &str, id: &str, ext: &str) {
    let prefix = format!("Orbit-{id}-");
    let Ok(read) = std::fs::read_dir(folder) else {
        return;
    };
    let mut names: Vec<_> = read
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with(&prefix) && n.ends_with(ext))
        .collect();
    names.sort_by(|a, b| b.cmp(a));
    for old in names.into_iter().skip(BACKUP_KEEP) {
        let _ = std::fs::remove_file(Path::new(folder).join(old));
    }
}

impl App {
    pub async fn run_backup(self: &Arc<Self>) {
        let job = {
            let mut g = self.lock();
            let Some(policy) = g.backups.policy.clone() else {
                return;
            };
            if g.backups.busy {
                return;
            }
            g.backups.busy = true;
            let data = g.vault.data.clone();
            let logins = g.creds.available.then(|| g.creds.list());
            (policy, data, logins)
        };
        self.notify();
        let (policy, data, logins) = job;
        let id = policy.id.clone();
        let result = tokio::task::spawn_blocking(move || -> Res<()> {
            let stamp = Utc::now().format("%Y%m%d-%H%M%S-%6f");
            let path = Path::new(&policy.folder).join(format!("Orbit-{}-{stamp}.orbit", policy.id));
            let bytes = vault::encode_backup(&data, &policy.password)?;
            crypto::atomic_write(&path, &bytes, false).map_err(|e| e.to_string())?;
            if let Some(list) = logins {
                let bytes = creds::encode_export(&list, &policy.password)?;
                let pw = path.with_extension("orbitlogins");
                crypto::atomic_write(&pw, &bytes, false).map_err(|e| e.to_string())?;
                prune(&policy.folder, &policy.id, ".orbitlogins");
            }
            prune(&policy.folder, &policy.id, ".orbit");
            Ok(())
        })
        .await
        .unwrap_or_else(|_| Err("Backup task failed.".into()));
        let ok = result.is_ok();
        {
            let mut g = self.lock();
            g.backups.busy = false;
            if g.backups.policy.as_ref().is_some_and(|p| p.id == id) {
                if ok {
                    let mut p = g.backups.policy.clone().unwrap_or_default();
                    p.last_success = Some(Utc::now());
                    let _ = g.backups.save(&p);
                    g.backups.policy = Some(p);
                    g.backups.last_error.clear();
                    g.backups.retry_after = None;
                } else {
                    g.backups.last_error =
                        "Scheduled backup failed. Check the selected folder and free space.".into();
                    g.backups.retry_after =
                        Some(Utc::now() + chrono::Duration::seconds(BACKUP_RETRY_SECS as i64));
                }
            }
        }
        if ok {
            self.info("Scheduled encrypted backup saved (latest seven retained).");
        } else {
            self.log(
                "Scheduled backup failed. Check the selected folder and free space.",
                "error",
            ); //teemto pagalies was the best pod racer
        }
        self.notify();
    }

    pub fn tick_backups(self: &Arc<Self>) {
        if self.demo || !self.lock().backups.due() {
            return;
        }
        let app = self.clone();
        tokio::spawn(async move { app.run_backup().await });
    }
}
