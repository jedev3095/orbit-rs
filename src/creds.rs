use crate::crypto::{self, Res};
use crate::limits::*;
use crate::models::Account;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

const ENTROPY: &[u8] = b"Orbit.LocalPasswords.v1";
pub const MAGIC: &[u8; 8] = b"ORBITPW1";
const WEBSITE: &str = "https://www.roblox.com";

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedLogin {
    pub id: Uuid,
    pub name: String,
    pub website: String,
    pub username: String,
    pub password: String,
    pub linked_user_id: Option<i64>,
    pub added_utc: Option<DateTime<Utc>>,
    pub verified_utc: Option<DateTime<Utc>>,
}

impl Default for SavedLogin {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            name: "Roblox".into(),
            website: WEBSITE.into(),
            username: String::new(),
            password: String::new(),
            linked_user_id: None,
            added_utc: None,
            verified_utc: None,
        }
    }
}

impl std::fmt::Debug for SavedLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SavedLogin")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("username", &self.username)
            .field("password", &"[hidden]")
            .finish()
    }
}

pub struct CredentialVault {
    entries: Vec<SavedLogin>,
    path: PathBuf,
    pub available: bool,
}

pub fn roblox_website(website: &str) -> bool {
    if website.trim().is_empty() {
        return false;
    }
    let text = if website.contains("://") {
        website.to_string()
    } else {
        format!("https://{website}")
    };
    match url::Url::parse(&text) {
        Ok(u) => {
            let host = u
                .host_str()
                .unwrap_or("")
                .trim_end_matches('.')
                .to_ascii_lowercase();
            (u.scheme() == "https" || u.scheme() == "http")
                && (host == "roblox.com" || host.ends_with(".roblox.com"))
        }
        Err(_) => false,
    }
}

fn validate(items: Vec<SavedLogin>) -> Res<Vec<SavedLogin>> {
    if items.len() > MAX_LOGINS {
        return Err("A password vault can contain up to 5,000 logins.".into());
    }
    for e in &items {
        if e.id.is_nil()
            || !roblox_website(&e.website)
            || e.username.trim().is_empty()
            || e.username.chars().count() > MAX_USER_LEN
            || e.password.is_empty()
            || e.password.chars().count() > MAX_PASS_LEN
            || e.name.chars().count() > MAX_NAME_LEN
            || e.linked_user_id.is_some_and(|v| v <= 0)
        {
            return Err("Each login needs a Roblox website, username/email and password within the supported limits.".into());
        }
    }
    let mut ids: Vec<_> = items.iter().map(|e| e.id).collect();
    ids.sort();
    ids.dedup();
    if ids.len() != items.len() {
        return Err("The password vault contains duplicate identifiers.".into());
    }
    Ok(items
        .into_iter()
        .map(|mut e| {
            e.website = WEBSITE.into();
            e
        })
        .collect())
}

fn decode_local(bytes: &[u8]) -> Res<Vec<SavedLogin>> {
    let mut plain = crypto::unprotect(bytes, Some(ENTROPY))?;
    let parsed = serde_json::from_slice::<Vec<SavedLogin>>(&plain).map_err(|e| e.to_string());
    zeroize::Zeroize::zeroize(&mut plain);
    validate(parsed?)
}

fn same_login(a: &SavedLogin, b: &SavedLogin) -> bool {
    a.username.eq_ignore_ascii_case(&b.username) && a.password == b.password && a.name == b.name
}

impl CredentialVault {
    pub fn new(dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join("logins.dat");
        let mut vault = Self {
            entries: vec![],
            path,
            available: true,
        };
        if vault.path.exists() {
            let loaded = std::fs::metadata(&vault.path)
                .ok()
                .filter(|m| m.len() <= MAX_FILE_BYTES)
                .and_then(|_| std::fs::read(&vault.path).ok())
                .and_then(|b| decode_local(&b).ok());
            match loaded {
                Some(list) => vault.entries = list,
                None => vault.available = false,
            }
        }
        vault
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }
    pub fn secrets(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.password.clone()).collect()
    }
    pub fn list(&self) -> Vec<SavedLogin> {
        self.entries.clone()
    }
    pub fn get(&self, id: Uuid) -> Res<SavedLogin> {
        self.entries
            .iter()
            .find(|e| e.id == id)
            .cloned()
            .ok_or_else(|| "Saved login not found.".to_string())
    }

    fn write(&mut self, next: Vec<SavedLogin>) -> Res<()> {
        if !self.available {
            return Err(
                "The password vault could not be decrypted. Restore its backup before changing it."
                    .into(),
            );
        }
        let (validated, protected) = Self::encode(next)?;
        crypto::atomic_write(&self.path, &protected, true).map_err(|e| e.to_string())?;
        self.entries = validated;
        Ok(())
    }

    fn encode(next: Vec<SavedLogin>) -> Res<(Vec<SavedLogin>, Vec<u8>)> {
        let validated = validate(next)?;
        let mut bytes = serde_json::to_vec_pretty(&validated).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_VAULT_BYTES {
            zeroize::Zeroize::zeroize(&mut bytes);
            return Err("The password vault exceeds its supported encrypted size.".into());
        }
        let protected = crypto::protect(&bytes, Some(ENTROPY));
        zeroize::Zeroize::zeroize(&mut bytes);
        Ok((validated, protected?))
    }

    pub fn for_account(&self, account: &Account) -> Option<SavedLogin> {
        let linked: Vec<&SavedLogin> = self
            .entries
            .iter()
            .filter(|e| e.linked_user_id == Some(account.user_id))
            .collect();
        if linked.len() == 1 {
            let selected = linked[0];
            let conflict = self.entries.iter().any(|e| {
                e.id != selected.id
                    && (e.linked_user_id.is_none() || e.linked_user_id == Some(account.user_id))
                    && e.username.eq_ignore_ascii_case(&selected.username)
                    && e.password != selected.password
                    && (selected.verified_utc.is_none()
                        || e.added_utc.is_none()
                        || e.added_utc > selected.verified_utc)
            });
            return if conflict {
                None
            } else {
                Some(selected.clone())
            };
        }
        if linked.len() > 1 {
            return None;
        }
        let matches: Vec<&SavedLogin> = self
            .entries
            .iter()
            .filter(|e| {
                e.username.eq_ignore_ascii_case(&account.username)
                    && (e.linked_user_id.is_none() || e.linked_user_id == Some(account.user_id))
            })
            .collect();
        if matches.len() == 1 {
            Some(matches[0].clone())
        } else {
            None
        }
    }

    pub fn save(&mut self, mut entry: SavedLogin) -> Res<()> {
        let existing = self.entries.iter().find(|e| e.id == entry.id).cloned();
        let changed = existing.as_ref().is_some_and(|e| {
            e.password != entry.password || !e.username.eq_ignore_ascii_case(&entry.username)
        });
        entry.added_utc = existing
            .as_ref()
            .and_then(|e| e.added_utc)
            .or(entry.added_utc)
            .or(Some(Utc::now()));
        if changed {
            entry.verified_utc = None;
        }
        let mut next: Vec<SavedLogin> = self
            .entries
            .iter()
            .filter(|e| e.id != entry.id)
            .cloned()
            .collect();
        next.push(entry);
        self.write(next)
    }

    pub fn delete(&mut self, id: Uuid) -> Res<()> {
        let next = self
            .entries
            .iter()
            .filter(|e| e.id != id)
            .cloned()
            .collect();
        self.write(next)
    }

    fn prepare_import(
        &self,
        imported: Vec<SavedLogin>,
        preserve_links: bool,
    ) -> Res<(Vec<SavedLogin>, usize)> {
        if !self.available {
            return Err(
                "The password vault could not be decrypted. Restore its backup before changing it."
                    .into(),
            );
        }
        let incoming = validate(imported)?;
        let mut next = self.entries.clone();
        let mut added = 0;
        for entry in incoming {
            if next.iter().any(|e| {
                same_login(e, &entry)
                    && (!preserve_links
                        || entry.linked_user_id.is_none()
                        || e.linked_user_id == entry.linked_user_id)
            }) {
                continue;
            }
            let mut fresh = entry.clone();
            fresh.id = Uuid::new_v4();
            fresh.linked_user_id = if preserve_links {
                entry.linked_user_id
            } else {
                None
            };
            fresh.added_utc = Some(Utc::now());
            fresh.verified_utc = None;
            next.push(fresh);
            added += 1;
        }
        let next = validate(next)?;
        let mut bytes = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
        let too_large = bytes.len() > MAX_VAULT_BYTES;
        zeroize::Zeroize::zeroize(&mut bytes);
        if too_large {
            return Err("The password vault exceeds its supported encrypted size.".into());
        }
        Ok((next, added))
    }

    pub fn import_with_accounts(
        &mut self,
        imported: Vec<SavedLogin>,
        vault: &crate::vault::Vault,
    ) -> Res<usize> {
        let (next, added) = self.prepare_import(imported, true)?;
        let (validated, protected) = Self::encode(next)?;
        // Stage the password write first. Neither in-memory store changes until both files commit.
        let staged =
            crypto::stage_write(&self.path, &protected, true).map_err(|e| e.to_string())?;
        let file = vault.file();
        let existed = file.try_exists().map_err(|e| e.to_string())?;
        // Kept in memory so a rollback leaves the recovery copy in place.
        let before = existed
            .then(|| std::fs::read(&file))
            .transpose()
            .map_err(|e| e.to_string())?;
        let written = vault.save()?;
        if let Err(error) = staged.commit() {
            let rollback = match before {
                _ if !written => Ok(()),
                Some(bytes) => crypto::atomic_write(&file, &bytes, false),
                None => std::fs::remove_file(&file),
            };
            rollback.map_err(|e| format!("Password import failed ({error}). Account rollback failed ({e}). Check the vault backup before continuing."))?;
            return Err(error.to_string());
        }
        self.entries = validated;
        Ok(added)
    }

    pub fn import(&mut self, imported: Vec<SavedLogin>, preserve_links: bool) -> Res<usize> {
        let (next, added) = self.prepare_import(imported, preserve_links)?;
        self.write(next)?;
        Ok(added)
    }

    pub fn import_description(&self, entry: &SavedLogin) -> &'static str {
        if self.entries.iter().any(|e| same_login(e, entry)) {
            "Exact duplicate already saved"
        } else if self
            .entries
            .iter()
            .any(|e| e.username.eq_ignore_ascii_case(&entry.username))
        {
            "Same username/email: keep as separate login"
        } else {
            "New login"
        }
    }

    pub fn is_duplicate(&self, entry: &SavedLogin, preserve_links: bool) -> bool {
        self.entries.iter().any(|e| {
            same_login(e, entry)
                && (!preserve_links
                    || entry.linked_user_id.is_none()
                    || e.linked_user_id == entry.linked_user_id)
        })
    }

    pub fn link(&mut self, id: Uuid, user_id: i64) -> Res<()> {
        let entry = self.get(id)?;
        if entry.linked_user_id.is_some_and(|v| v != user_id) {
            return Ok(());
        }
        let next = self
            .entries
            .iter()
            .cloned()
            .map(|mut e| {
                if e.id == id {
                    e.linked_user_id = Some(user_id);
                    e.verified_utc = Some(Utc::now());
                } else if e.linked_user_id == Some(user_id) {
                    e.linked_user_id = None;
                }
                e
            })
            .collect();
        self.write(next)
    }

    pub fn restore_previous(&mut self) -> Res<()> {
        let backup = self.path.with_extension("dat.backup");
        let bytes = std::fs::read(&backup).map_err(|e| e.to_string())?;
        let restored = decode_local(&bytes)?;
        if self.path.exists() {
            let _ = std::fs::copy(
                &self.path,
                self.path
                    .with_extension(format!("dat.unreadable-{}", Uuid::new_v4().simple())),
            );
        }
        let tmp = self.path.with_extension("dat.restore");
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())?;
        self.entries = restored;
        self.available = true;
        Ok(())
    }

    pub fn export(&self, password: &str) -> Res<Vec<u8>> {
        if !self.available {
            return Err("The password vault is unavailable.".into());
        }
        encode_export(&self.entries, password)
    }
}

pub fn encode_export(entries: &[SavedLogin], password: &str) -> Res<Vec<u8>> {
    let validated = validate(entries.to_vec())?;
    let mut plain = serde_json::to_vec(&validated).map_err(|e| e.to_string())?;
    if plain.len() > MAX_VAULT_BYTES {
        return Err("The password export is too large.".into());
    }
    let sealed = crypto::seal(MAGIC, password, &plain);
    zeroize::Zeroize::zeroize(&mut plain);
    sealed
}

pub fn decode_export(bytes: &[u8], password: &str) -> Res<Vec<SavedLogin>> {
    let mut plain = crypto::open(
        MAGIC,
        password,
        bytes,
        "Wrong export password or damaged export.",
    )?;
    let parsed = serde_json::from_slice::<Vec<SavedLogin>>(&plain)
        .map_err(|_| "Wrong export password or damaged export.".to_string());
    zeroize::Zeroize::zeroize(&mut plain);
    validate(parsed?)
}
