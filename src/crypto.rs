//! Encrypts everything Pastejay writes to disk.

use chacha20poly1305::aead::{Aead, Generate, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

use crate::classify::Kind;

const NONCE_LENGTH: usize = 24;

/// Seals and opens clipboard content with one secret key.
pub struct Vault {
    cipher: XChaCha20Poly1305,
    fingerprint_key: [u8; 32],
}

impl Vault {
    pub fn new(key: &[u8; 32]) -> Self {
        // Separate keys, so fingerprints reveal nothing about the encryption.
        // Never change these texts, not even the old name of the app in them:
        // they are part of the key, so every saved history would be unreadable.
        let content_key = blake3::derive_key("ClipVault 2026 content encryption", key);
        Vault {
            cipher: XChaCha20Poly1305::new(&content_key.into()),
            fingerprint_key: blake3::derive_key("ClipVault 2026 content fingerprint", key),
        }
    }

    /// Encrypts `plain`. The same input gives a different result every time.
    pub fn seal(&self, plain: &[u8]) -> Vec<u8> {
        let nonce = XNonce::generate();
        let encrypted = self
            .cipher
            .encrypt(&nonce, plain)
            .expect("clipboard content is far below the cipher's size limit");
        let mut sealed = Vec::with_capacity(NONCE_LENGTH + encrypted.len());
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(&encrypted);
        sealed
    }

    /// Decrypts something made by `seal`, or `None` if the key is wrong or the
    /// data was damaged.
    pub fn open(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, encrypted) = sealed.split_at_checked(NONCE_LENGTH)?;
        let nonce = XNonce::try_from(nonce).ok()?;
        self.cipher.decrypt(&nonce, encrypted).ok()
    }

    /// Identifies identical content without revealing what it is.
    pub fn fingerprint(&self, kind: Kind, content: &[u8]) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new_keyed(&self.fingerprint_key);
        hasher.update(&[kind as u8]);
        hasher.update(content);
        hasher.finalize().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_content_opens_again() {
        let vault = Vault::new(&[1; 32]);
        assert_eq!(
            vault.open(&vault.seal(b"hello")).as_deref(),
            Some(&b"hello"[..])
        );
    }

    #[test]
    fn sealing_twice_never_gives_the_same_bytes() {
        let vault = Vault::new(&[1; 32]);
        assert_ne!(vault.seal(b"hello"), vault.seal(b"hello"));
    }

    #[test]
    fn a_different_key_cannot_open_it() {
        let sealed = Vault::new(&[1; 32]).seal(b"hello");
        assert!(!sealed.is_empty());
        assert_eq!(Vault::new(&[2; 32]).open(&sealed), None);
    }

    #[test]
    fn damaged_or_cut_off_data_is_rejected() {
        let vault = Vault::new(&[1; 32]);
        let mut sealed = vault.seal(b"hello");
        assert_eq!(vault.open(&sealed[..sealed.len().min(10)]), None);
        *sealed.last_mut().expect("sealed data is not empty") ^= 1;
        assert_eq!(vault.open(&sealed), None);
    }

    #[test]
    fn fingerprints_match_only_for_the_same_content_kind_and_key() {
        let vault = Vault::new(&[1; 32]);
        let print = vault.fingerprint(Kind::Text, b"hello");
        assert_eq!(print, vault.fingerprint(Kind::Text, b"hello"));
        assert_ne!(print, vault.fingerprint(Kind::Text, b"hello!"));
        assert_ne!(print, vault.fingerprint(Kind::Files, b"hello"));
        assert_ne!(
            print,
            Vault::new(&[2; 32]).fingerprint(Kind::Text, b"hello")
        );
    }
}
