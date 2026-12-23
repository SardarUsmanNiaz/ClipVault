//! The secret key that protects the history.
//!
//! Windows encrypts the key file for the signed-in user (DPAPI), so copying
//! ClipVault's files to another PC or account doesn't make them readable.

use std::fmt;
use std::path::Path;

use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Generate, Key};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;

#[derive(Debug)]
pub enum Error {
    /// The key file could not be read or written.
    File(std::io::Error),
    /// The key exists, but Windows can't unlock it for this user.
    Locked,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::File(error) => write!(f, "could not use the key file: {error}"),
            Error::Locked => f.write_str("Windows could not unlock the key for this user"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::File(error)
    }
}

/// Loads the key, or creates one the first time. An existing key file is never
/// replaced, because the history would be lost with it.
pub fn load_or_create(path: &Path) -> Result<[u8; 32], Error> {
    match std::fs::read(path) {
        Ok(locked) => {
            let key = unprotect(&locked).ok_or(Error::Locked)?;
            key.try_into().map_err(|_| Error::Locked)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let key: [u8; 32] = Key::<XChaCha20Poly1305>::generate().into();
            let locked = protect(&key).ok_or(Error::Locked)?;
            // Renaming means a crash can't leave half a key behind.
            let unfinished = path.with_extension("new");
            std::fs::write(&unfinished, locked)?;
            std::fs::rename(&unfinished, path)?;
            Ok(key)
        }
        Err(error) => Err(error.into()),
    }
}

fn protect(plain: &[u8]) -> Option<Vec<u8>> {
    let input = blob(plain);
    let mut output = CRYPT_INTEGER_BLOB::default();
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: `input` points at `plain`, which outlives the call.
    unsafe {
        CryptProtectData(&input, PCWSTR::null(), None, None, None, flags, &mut output).ok()?;
        Some(take(output))
    }
}

fn unprotect(locked: &[u8]) -> Option<Vec<u8>> {
    let input = blob(locked);
    let mut output = CRYPT_INTEGER_BLOB::default();
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: `input` points at `locked`, which outlives the call.
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, flags, &mut output).ok()?;
        Some(take(output))
    }
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    }
}

/// Copies memory that Windows allocated, then frees it.
///
/// # Safety
/// `blob` must come from a successful DPAPI call.
unsafe fn take(blob: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let bytes = std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(blob.pbData.cast())));
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_key_comes_back_every_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key");
        let first = load_or_create(&path).unwrap();
        assert_ne!(first, [0; 32]);
        assert_eq!(load_or_create(&path).unwrap(), first);
    }

    #[test]
    fn every_install_gets_its_own_key() {
        let dir = tempfile::tempdir().unwrap();
        let one = load_or_create(&dir.path().join("one")).unwrap();
        let two = load_or_create(&dir.path().join("two")).unwrap();
        assert_ne!(one, two);
    }

    #[test]
    fn the_key_file_does_not_contain_the_key_itself() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key");
        let key = load_or_create(&path).unwrap();
        let file = std::fs::read(&path).unwrap();
        assert!(memchr::memmem::find(&file, &key).is_none());
    }

    #[test]
    fn a_damaged_key_file_is_reported_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key");
        std::fs::write(&path, b"damaged").unwrap();
        assert!(matches!(load_or_create(&path), Err(Error::Locked)));
        assert_eq!(std::fs::read(&path).unwrap(), b"damaged");
    }
}
