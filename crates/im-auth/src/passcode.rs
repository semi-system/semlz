use std::sync::Arc;

use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::Zeroizing;

use crate::{SecretError, SecretStore};

const NAME: &str = "passcode";
const TRIES: &str = "passcode-tries";
const SALT: usize = 16;
const HASH: usize = 32;
/// Comes first, so that the way of hashing can change later.
const FORM: u8 = 1;

/// The code that opens the interface. Only a salted hash of it is kept, beside the keys. It keeps
/// people out who sit down at this machine; the data is encrypted with keys of its own.
pub struct Passcode {
    secrets: Arc<dyn SecretStore>,
}

impl Passcode {
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        Self { secrets }
    }

    /// Blocks, like everything here.
    pub fn is_set(&self) -> Result<bool, SecretError> {
        Ok(self.secrets.get(NAME)?.is_some())
    }

    /// Whether it is the right one. Any is, if none was set.
    pub fn check(&self, code: &str) -> Result<bool, SecretError> {
        let Some(kept) = self.secrets.get(NAME)? else {
            return Ok(true);
        };
        if kept.len() != 1 + SALT + HASH || kept[0] != FORM {
            // Damaged, or from a later version: nobody is let in by accident.
            return Ok(false);
        }
        let (salt, hash) = kept[1..].split_at(SALT);
        let found = hash_of(code, salt)?;
        let different = found.iter().zip(hash).fold(0, |sum, (a, b)| sum | (a ^ b));
        Ok(different == 0)
    }

    pub fn set(&self, code: &str) -> Result<(), SecretError> {
        let mut kept = vec![FORM; 1 + SALT];
        getrandom::fill(&mut kept[1..]).map_err(|_| SecretError::Unavailable)?;
        let hash = hash_of(code, &kept[1..])?;
        kept.extend_from_slice(&*hash);
        self.secrets.set(NAME, &kept)
    }

    pub fn remove(&self) -> Result<(), SecretError> {
        self.keep_tries(None)?;
        self.secrets.delete(NAME)
    }

    /// What was kept about wrong codes, for whoever makes guessing slow.
    pub fn tries(&self) -> Result<Option<Vec<u8>>, SecretError> {
        self.secrets.get(TRIES)
    }

    pub fn keep_tries(&self, tries: Option<&[u8]>) -> Result<(), SecretError> {
        match tries {
            Some(tries) => self.secrets.set(TRIES, tries),
            None => self.secrets.delete(TRIES),
        }
    }
}

fn hash_of(code: &str, salt: &[u8]) -> Result<Zeroizing<[u8; HASH]>, SecretError> {
    let mut hash = Zeroizing::new([0; HASH]);
    let params = Params::new(19 * 1024, 2, 1, Some(HASH)).map_err(|_| SecretError::Unavailable)?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(code.as_bytes(), salt, &mut *hash)
        .map_err(|_| SecretError::Unavailable)?;
    Ok(hash)
}
