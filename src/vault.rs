use crate::crypto::{self, Res};
use crate::models::*;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const ENTROPY: &[u8] = b"Orbit.AccountVault.v1";
const MAGIC: &[u8; 8] = b"ORBIT01\n";

pub struct Vault {
    pub dir: PathBuf,
    pub data: Database,
}

impl Vault {
    pub fn new(dir: &Path) -> Vault {
        let _ = std::fs::create_dir_all(dir);
        Vault {
            dir: dir.to_path_buf(),
            data: Database::default(),
        }
    }

    pub fn file(&self) -> PathBuf {
        self.dir.join("vault.dat")
    }

    pub fn load(&mut self) -> Res<()> {
        let path = self.file();
        if !path.exists() {
            return Ok(());
        }
        let fail = || {
            "The vault could not be opened. Your existing file has been preserved. Restore an Orbit backup or use the original Windows account.".to_string()
        };
        let bytes = std::fs::read(&path).map_err(|_| fail())?;
        let mut plain = crypto::unprotect(&bytes, Some(ENTROPY)).map_err(|_| fail())?;
        let parsed = serde_json::from_slice::<Database>(&plain);
        zeroize::Zeroize::zeroize(&mut plain);
        self.data = parsed.map_err(|_| fail())?;
        Ok(())
    }

    pub fn save(&self) -> Res<()> {
        let mut plain = serde_json::to_vec_pretty(&self.data).map_err(|e| e.to_string())?;
        let protected = crypto::protect(&plain, Some(ENTROPY));
        zeroize::Zeroize::zeroize(&mut plain);
        crypto::atomic_write(&self.file(), &protected?, true).map_err(|e| e.to_string())
    }

    pub fn change<T>(&mut self, edit: impl FnOnce(&mut Database) -> Res<T>) -> Res<T> {
        let mut next = Self {
            dir: self.dir.clone(),
            data: self.data.clone(),
        };
        let result = edit(&mut next.data)?;
        next.save()?;
        self.data = next.data;
        Ok(result)
    }

    pub fn export(&self, password: &str) -> Res<Vec<u8>> {
        encode_backup(&self.data, password)
    }

    pub fn restore_previous(&mut self) -> Res<()> {
        let backup = self.dir.join("vault.dat.backup");
        let bytes = std::fs::read(&backup).map_err(|e| e.to_string())?;
        let plain = crypto::unprotect(&bytes, Some(ENTROPY))?;
        let recovered: Database = serde_json::from_slice(&plain).map_err(|e| e.to_string())?;
        let file = self.file();
        if file.exists() {
            let _ = std::fs::copy(
                &file,
                self.dir
                    .join(format!("vault.dat.unreadable-{}", Uuid::new_v4().simple())),
            );
        }
        std::fs::write(self.dir.join("vault.dat.restore"), &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(self.dir.join("vault.dat.restore"), &file).map_err(|e| e.to_string())?;
        self.data = recovered;
        Ok(())
    }

    pub fn prepare_merge(accounts: Vec<Account>) -> Res<Vec<Account>> {
        let mut out = accounts;
        for a in out.iter_mut() {
            if a.user_id <= 0 || a.username.trim().is_empty() {
                return Err("An imported account has no valid user ID or username.".into());
            }
            a.security_token = clean_cookie(&a.security_token)?;
            a.group = a.group.trim().to_string();
        }
        Ok(out)
    }

    #[cfg(test)]
    pub fn merge(&mut self, accounts: Vec<Account>) -> Res<usize> {
        self.change(|data| Self::merge_into(data, accounts))
    }

    pub fn merge_into(data: &mut Database, accounts: Vec<Account>) -> Res<usize> {
        let incoming = Self::prepare_merge(accounts)?;
        let mut added = 0;
        for mut a in incoming {
            if let Some(existing) = data.accounts.iter_mut().find(|x| x.user_id == a.user_id) {
                existing.security_token = a.security_token;
                existing.rt.status = "Unchecked".into();
                existing.rt.last_error.clear();
            } else {
                a.id = Uuid::new_v4();
                data.accounts.push(a);
                added += 1;
            }
        }
        Ok(added)
    }
}

pub fn encode_backup(data: &Database, password: &str) -> Res<Vec<u8>> {
    let mut plain = serde_json::to_vec(data).map_err(|e| e.to_string())?;
    let sealed = crypto::seal(MAGIC, password, &plain);
    zeroize::Zeroize::zeroize(&mut plain);
    sealed
}

pub fn decode_backup(bytes: &[u8], password: &str) -> Res<Database> {
    let mut plain = crypto::open(
        MAGIC,
        password,
        bytes,
        "Wrong backup password or damaged backup.",
    )?;
    let parsed = serde_json::from_slice::<Database>(&plain)
        .map_err(|_| "Wrong backup password or damaged backup.".to_string());
    zeroize::Zeroize::zeroize(&mut plain);
    parsed
}
