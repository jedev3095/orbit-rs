use crate::limits::*;
use aes_gcm::aead::{AeadInPlace, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use rand::RngExt;
use sha2::Sha256;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use zeroize::Zeroize;

pub type Res<T> = Result<T, String>;

pub fn protect(plain: &[u8], entropy: Option<&[u8]>) -> Res<Vec<u8>> {
    dpapi(plain, entropy, true)
}

pub fn unprotect(data: &[u8], entropy: Option<&[u8]>) -> Res<Vec<u8>> {
    dpapi(data, entropy, false)
}

fn dpapi(input: &[u8], entropy: Option<&[u8]>, protect: bool) -> Res<Vec<u8>> {
    unsafe {
        let blob = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_ptr() as *mut u8,
        };
        let ent = entropy.map(|e| CRYPT_INTEGER_BLOB {
            cbData: e.len() as u32,
            pbData: e.as_ptr() as *mut u8,
        });
        let ent_ptr = ent.as_ref().map(|e| e as *const CRYPT_INTEGER_BLOB);
        let mut out = CRYPT_INTEGER_BLOB::default();
        let result = if protect {
            CryptProtectData(
                &blob,
                None,
                ent_ptr,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &blob,
                None,
                ent_ptr,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        result.map_err(|_| "Windows data protection failed.".to_string())?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        if !protect {
            std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        }
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Ok(bytes)
    }
}

fn derive(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, PBKDF2_ROUNDS, &mut key);
    key
}

pub fn seal(magic: &[u8; 8], password: &str, plain: &[u8]) -> Res<Vec<u8>> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err("Use a password of at least 12 characters.".into());
    }
    let mut rng = rand::rng();
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    rng.fill(&mut salt);
    rng.fill(&mut nonce);
    let mut key = derive(password, &salt);
    let cipher =
        Aes256Gcm::new_from_slice(&key).map_err(|_| "Could not start encryption.".to_string())?;
    key.zeroize();
    let mut buffer = plain.to_vec();
    let tag = cipher
        .encrypt_in_place_detached(Nonce::from_slice(&nonce), magic, &mut buffer)
        .map_err(|_| "Encryption failed.".to_string())?;
    let mut out = Vec::with_capacity(HEADER_LEN + buffer.len());
    out.extend_from_slice(magic);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&tag);
    out.extend_from_slice(&buffer);
    Ok(out)
}

pub fn open(magic: &[u8; 8], password: &str, bytes: &[u8], wrong: &str) -> Res<Vec<u8>> {
    if bytes.len() < HEADER_LEN
        || bytes.len() as u64 > MAX_FILE_BYTES
        || &bytes[..MAGIC_LEN] != magic
    {
        return Err("This is not an Orbit file.".into());
    }
    let mut key = derive(password, &bytes[MAGIC_LEN..MAGIC_LEN + SALT_LEN]);
    let cipher =
        Aes256Gcm::new_from_slice(&key).map_err(|_| "Could not start decryption.".to_string())?;
    key.zeroize();
    let mut buffer = bytes[HEADER_LEN..].to_vec();
    cipher
        .decrypt_in_place_detached(
            Nonce::from_slice(&bytes[MAGIC_LEN + SALT_LEN..MAGIC_LEN + SALT_LEN + NONCE_LEN]),
            magic,
            &mut buffer,
            aes_gcm::Tag::from_slice(&bytes[MAGIC_LEN + SALT_LEN + NONCE_LEN..HEADER_LEN]),
        )
        .map_err(|_| wrong.to_string())?;
    Ok(buffer)
}

pub fn atomic_write(path: &std::path::Path, bytes: &[u8], backup: bool) -> std::io::Result<()> {
    stage_write(path, bytes, backup)?.commit()
}

pub struct StagedWrite {
    tmp: std::path::PathBuf,
    path: std::path::PathBuf,
}

impl StagedWrite {
    pub fn commit(self) -> std::io::Result<()> {
        std::fs::rename(&self.tmp, &self.path)
    }
}

impl Drop for StagedWrite {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.tmp);
    }
}

pub fn stage_write(
    path: &std::path::Path,
    bytes: &[u8],
    backup: bool,
) -> std::io::Result<StagedWrite> {
    use std::io::Write;
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or(""),
        uuid::Uuid::new_v4()
    ));
    let staged = StagedWrite {
        tmp,
        path: path.to_owned(),
    };
    {
        let mut f = std::fs::File::create_new(&staged.tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if backup && path.try_exists()? {
        let bak = path.with_extension(format!(
            "{}.backup",
            path.extension().and_then(|e| e.to_str()).unwrap_or("")
        ));
        atomic_write(&bak, &std::fs::read(path)?, false)?;
    }
    Ok(staged)
}
