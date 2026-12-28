//! The backup that a computer makes for the phone. See docs/plans/2026-12-28-m8-the-last-four.md.

use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::CryptoError;

/// Both are the same in every official client.
const INTERNAL_SECRET: &[u8] = b"ZPROTO_BACKUP_INTERNAL_SECRET_v1_9a8b7c6d";
const CLIENT_SECRET: &[u8] = b"zT9kL4pW2vN7mX5qR8jC1fH3bB6gY0dM9wK8cQ2sZ5tF7nV4xP1hJ3rL6yG0bD5j";
const KEY_NAME: &[u8] = b"zproto_backup_key_server_base_v1";
const PIECE_NAME: &[u8] = b"zproto_backup_encryption_v1";
const NONCE: usize = 12;

/// Of one backup. Half of what it comes from is known to the server, and half was chosen here.
pub struct BackupKey(ChaCha20Poly1305);

impl BackupKey {
    pub const SALT: usize = 32;

    pub fn random_salt() -> Result<[u8; Self::SALT], CryptoError> {
        let mut salt = [0; Self::SALT];
        getrandom::fill(&mut salt).map_err(|_| CryptoError::MissingKey)?;
        Ok(salt)
    }

    pub fn new(server_nonce: &[u8], salt: &[u8]) -> Result<Self, CryptoError> {
        // The first step of HKDF is taken twice, once with each secret.
        let (inner, _) = Hkdf::<Sha256>::extract(Some(INTERNAL_SECRET), salt);
        let known = Zeroizing::new([server_nonce, CLIENT_SECRET].concat());
        let mut key = Zeroizing::new([0; 32]);
        Hkdf::<Sha256>::new(Some(&inner), &known)
            .expand(KEY_NAME, &mut *key)
            .map_err(|_| CryptoError::Malformed)?;
        Ok(Self(ChaCha20Poly1305::new((&*key).into())))
    }

    /// One block of the file, without its length.
    pub fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let mut nonce = [0; NONCE];
        getrandom::fill(&mut nonce).map_err(|_| CryptoError::MissingKey)?;
        let payload = Payload {
            msg: plain,
            aad: PIECE_NAME,
        };
        let sealed = self.0.encrypt((&nonce).into(), payload);
        Ok([&nonce[..], &sealed.map_err(|_| CryptoError::Malformed)?].concat())
    }

    pub fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let (nonce, sealed) = sealed
            .split_first_chunk::<NONCE>()
            .ok_or(CryptoError::Malformed)?;
        let payload = Payload {
            msg: sealed,
            aad: PIECE_NAME,
        };
        self.0
            .decrypt(nonce.into(), payload)
            .map_err(|_| CryptoError::Malformed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> BackupKey {
        let nonce: Vec<u8> = (0..32).collect();
        let salt: Vec<u8> = (100..132).collect();
        BackupKey::new(&nonce, &salt).unwrap()
    }

    /// Made by the module of the official client from the same made-up nonce and salt.
    #[test]
    fn what_the_official_client_seals_can_be_opened() {
        let sealed = concat!(
            "40413a36d512360d9a5bf84c5fa393d1310c081389d3285037b1f121",
            "d6243b8a9ca57a8581b892d7ba723c78"
        );
        let sealed: Vec<u8> = (0..sealed.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&sealed[at..at + 2], 16).unwrap())
            .collect();
        assert_eq!(key().open(&sealed).unwrap(), b"aaaaaaaaaaaaaaaa");
    }

    #[test]
    fn a_block_is_sealed_differently_every_time_and_shows_changes() {
        let key = key();
        let mut sealed = key.seal("xin chào".as_bytes()).unwrap();
        assert_ne!(sealed, key.seal("xin chào".as_bytes()).unwrap());
        assert_eq!(key.open(&sealed).unwrap(), "xin chào".as_bytes());
        let other = BackupKey::new(b"other", b"salt").unwrap();
        assert!(other.open(&sealed).is_err());
        sealed[20] ^= 1;
        assert!(key.open(&sealed).is_err());
        assert!(key.open(&sealed[..5]).is_err());
    }
}
