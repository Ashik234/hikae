//! Database key management: a random 32-byte key protected with Windows DPAPI (user scope).

use std::path::Path;

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

#[derive(thiserror::Error, Debug)]
pub enum CryptoError {
    #[error("key file unreadable")]
    KeyUnavailable,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("dpapi: {0}")]
    Dpapi(String),
}

const KEY_FILE: &str = "db.key";

/// Copies the output blob and frees the DPAPI-allocated buffer.
fn take_blob(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if out.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: DPAPI returned a buffer of `cbData` bytes at `pbData`, freed once below.
    unsafe {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        v
    }
}

fn input_blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    }
}

pub fn protect(plain: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let input = input_blob(plain);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `input` points at `plain` for the call; `out` receives a LocalAlloc'd buffer.
    unsafe {
        CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            .map_err(|e| CryptoError::Dpapi(e.to_string()))?;
    }
    Ok(take_blob(out))
}

pub fn unprotect(blob: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let input = input_blob(blob);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `input` points at `blob` for the call; `out` receives a LocalAlloc'd buffer.
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            .map_err(|e| CryptoError::Dpapi(e.to_string()))?;
    }
    Ok(take_blob(out))
}

pub fn load_or_create_key(dir: &Path) -> Result<[u8; 32], CryptoError> {
    let path = dir.join(KEY_FILE);
    // Only NotFound means "create"; any other read error must never lead to overwriting the key.
    match std::fs::read(&path) {
        Ok(blob) => {
            let plain = unprotect(&blob).map_err(|_| CryptoError::KeyUnavailable)?;
            return <[u8; 32]>::try_from(plain.as_slice())
                .map_err(|_| CryptoError::KeyUnavailable);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(CryptoError::Io(e)),
    }
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).map_err(|e| CryptoError::Dpapi(format!("rng: {e}")))?;
    let blob = protect(&key)?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("db.key.tmp");
    std::fs::write(&tmp, &blob)?;
    std::fs::rename(&tmp, &path)?;
    Ok(key)
}

pub fn key_hex(key: &[u8; 32]) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protect_round_trip() {
        let b = protect(b"secret").unwrap();
        assert_ne!(b, b"secret");
        assert_eq!(unprotect(&b).unwrap(), b"secret");
    }

    #[test]
    fn creates_then_reloads_same_key() {
        let d = tempfile::tempdir().unwrap();
        let k1 = load_or_create_key(d.path()).unwrap();
        let k2 = load_or_create_key(d.path()).unwrap();
        assert_eq!(k1, k2);
        assert!(d.path().join("db.key").exists());
    }

    #[test]
    fn corrupted_key_file_is_unavailable() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("db.key"), b"garbage").unwrap();
        assert!(matches!(
            load_or_create_key(d.path()),
            Err(CryptoError::KeyUnavailable)
        ));
    }

    #[test]
    fn unreadable_key_path_is_never_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("db.key");
        std::fs::create_dir(&p).unwrap();
        assert!(load_or_create_key(d.path()).is_err());
        assert!(p.is_dir());
    }

    #[test]
    fn key_hex_is_64_chars() {
        assert_eq!(key_hex(&[0xab; 32]).len(), 64);
    }
}
