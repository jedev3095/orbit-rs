use crate::app::Res;
use crate::creds::{CredentialVault, SavedLogin};
use crate::crypto;
use crate::limits::*;
use crate::models::{Account, Database, Game, Settings};
use crate::vault::{self, Vault};
use argon2::{Algorithm, Argon2, Params, Version};
use crypto_secretbox::aead::{AeadInPlace, KeyInit};
use crypto_secretbox::{Nonce, Tag, XSalsa20Poly1305};
use serde_json::Value;
use sha2::{Digest, Sha512};

const RAM_ENTROPY: &[u8] = b"ROBLOX ACCOUNT MANAGER | :) | BROUGHT TO YOU BUY ic3w0lf";
const RAM_MAGIC: &[u8] = b"Roblox Account Manager created by";
const ORBIT_MAGIC: &[u8] = b"ORBIT01\n";
const SODIUM_SALT_AT: usize = 64;
const SODIUM_NONCE_AT: usize = 80;
const SODIUM_CIPHER_AT: usize = 104;
const SODIUM_OPS: u32 = 6;
const SODIUM_MEM_KIB: u32 = 131072;

#[derive(Default)]
pub struct ImportData {
    pub accounts: Vec<Account>,
    pub logins: Vec<SavedLogin>,
    /// Only Orbit backups carry these.
    pub games: Vec<Game>,
    pub groups: Vec<String>,
    pub settings: Option<Settings>,
}

pub struct ImportResult {
    pub accounts_added: usize,
    pub passwords_added: usize,
}

fn sodium_open(bytes: &[u8], password: &str) -> Res<Vec<u8>> {
    if bytes.len() < SODIUM_MIN {
        return Err("Damaged account file.".into());
    }
    if password.is_empty() {
        return Err("Enter the password used by the original account manager.".into());
    }
    let secret = Sha512::digest(password.as_bytes());
    let params = Params::new(SODIUM_MEM_KIB, SODIUM_OPS, 1, Some(32))
        .map_err(|_| "Could not derive the legacy vault key.".to_string())?;
    let mut key = [0u8; 32];
    Argon2::new(Algorithm::Argon2i, Version::V0x13, params)
        .hash_password_into(
            &secret,
            &bytes[SODIUM_SALT_AT..SODIUM_SALT_AT + 16],
            &mut key,
        )
        .map_err(|_| "Could not derive the legacy vault key.".to_string())?;
    let cipher = XSalsa20Poly1305::new_from_slice(&key)
        .map_err(|_| "Could not derive the legacy vault key.".to_string())?;
    zeroize::Zeroize::zeroize(&mut key);
    let body = &bytes[SODIUM_CIPHER_AT..];
    let mut plain = body[16..].to_vec();
    let nonce = Nonce::from_slice(&bytes[SODIUM_NONCE_AT..SODIUM_NONCE_AT + 24]);
    cipher
        .decrypt_in_place_detached(nonce, b"", &mut plain, Tag::from_slice(&body[..16]))
        .map_err(|_| "Wrong legacy password or damaged account file.".to_string())?;
    Ok(plain)
}

pub fn read_contents(bytes: &[u8], password: &str) -> Res<ImportData> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Import file is too large.".into());
    }
    if bytes.starts_with(ORBIT_MAGIC) {
        let backup = vault::decode_backup(bytes, password)?;
        return Ok(ImportData {
            accounts: backup.accounts,
            games: backup.games,
            groups: backup.groups,
            settings: Some(backup.settings),
            ..ImportData::default()
        });
    }
    let mut plain: Vec<u8> = if bytes.starts_with(RAM_MAGIC) {
        sodium_open(bytes, password)?
    } else if !String::from_utf8_lossy(bytes).trim_start().starts_with('[') {
        crypto::unprotect(bytes, Some(RAM_ENTROPY))
            .map_err(|_| "Could not decrypt the selected file.".to_string())?
    } else {
        bytes.to_vec()
    };
    let parsed = serde_json::from_slice::<Value>(&plain);
    zeroize::Zeroize::zeroize(&mut plain);
    let items = parsed
        .ok()
        .and_then(|v| v.as_array().cloned())
        .ok_or("The account file has invalid account or password fields. Nothing was imported.")?;
    let pick = |n: &Value, a: &str, b: &str| {
        n.get(a)
            .or_else(|| n.get(b))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let mut accounts = vec![];
    let mut logins = vec![];
    for n in &items {
        let text = |a: &str, b: &str| pick(n, a, b).as_str().unwrap_or("").to_string();
        let user_id = pick(n, "UserID", "userId").as_i64().unwrap_or(0);
        let fields = n
            .get("Fields")
            .and_then(|f| serde_json::from_value(f.clone()).ok())
            .unwrap_or_default();
        let group = text("Group", "group");
        let account = Account {
            user_id,
            username: text("Username", "username"),
            security_token: text("SecurityToken", "securityToken"),
            alias: text("Alias", "alias"),
            description: text("Description", "description"),
            group,
            fields,
            ..Account::default()
        };
        let secret = text("Password", "password");
        if !secret.is_empty() {
            let name = if account.alias.trim().is_empty() {
                account.username.clone()
            } else {
                account.alias.clone()
            };
            logins.push(SavedLogin {
                name: name.chars().take(MAX_NAME_LEN).collect(),
                username: account.username.clone(),
                password: secret,
                linked_user_id: Some(account.user_id),
                ..SavedLogin::default()
            });
        }
        accounts.push(account);
    }
    Ok(ImportData {
        accounts,
        logins,
        ..ImportData::default()
    })
}

/// Adds what is missing. Settings are restored only into an empty vault, so
/// importing to recover one account does not undo current preferences.
fn merge(db: &mut Database, data: ImportData) -> Res<usize> {
    let fresh = db.accounts.is_empty() && db.games.is_empty() && db.groups.is_empty();
    let added = Vault::import_into(db, data.accounts)?;
    for game in data.games {
        if !db.games.iter().any(|g| g.place_id == game.place_id) {
            db.games.push(game);
        }
    }
    for group in data.groups {
        if !db.groups.contains(&group) {
            db.groups.push(group);
        }
    }
    if let Some(mut settings) = data.settings.filter(|_| fresh) {
        // A file must not switch on the local API or choose its token.
        settings.api_enabled = db.settings.api_enabled;
        settings.api_token = db.settings.api_token.clone();
        settings.api_port = settings.api_port.clamp(MIN_PORT as i32, MAX_PORT as i32);
        db.settings = settings;
    }
    Ok(added)
}

pub fn apply(
    vault: &mut Vault,
    creds: &mut CredentialVault,
    data: ImportData,
) -> Res<ImportResult> {
    let mut data = data;
    let logins = std::mem::take(&mut data.logins);
    let has_vault_data = !data.accounts.is_empty()
        || !data.games.is_empty()
        || !data.groups.is_empty()
        || data.settings.is_some();
    let (accounts_added, passwords_added) = if logins.is_empty() {
        (vault.change(|db| merge(db, data))?, 0)
    } else if !has_vault_data {
        (0, creds.import(logins, true)?)
    } else {
        let mut next = Vault {
            dir: vault.dir.clone(),
            data: vault.data.clone(),
        };
        let added = merge(&mut next.data, data)?;
        let passwords = creds.import_with_accounts(logins, &next)?;
        vault.data = next.data;
        (added, passwords)
    };
    Ok(ImportResult {
        accounts_added,
        passwords_added,
    })
}
