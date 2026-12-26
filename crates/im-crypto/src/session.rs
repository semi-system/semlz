use std::fmt;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use zeroize::Zeroizing;

use crate::{CryptoError, cbc_mode};

/// The key the server hands out at login. Wiped from memory when dropped.
#[derive(Clone)]
pub struct SessionKey(Zeroizing<Vec<u8>>);

impl SessionKey {
    pub fn from_base64(text: &str) -> Result<Self, CryptoError> {
        let key = Zeroizing::new(
            BASE64
                .decode(text.trim())
                .map_err(|_| CryptoError::Malformed)?,
        );
        if matches!(key.len(), 16 | 32) {
            Ok(Self(key))
        } else {
            Err(CryptoError::Malformed)
        }
    }

    /// For storing the key, encrypted, on this machine.
    pub fn to_base64(&self) -> Zeroizing<String> {
        Zeroizing::new(BASE64.encode(&*self.0))
    }

    pub fn seal(&self, plain: &[u8]) -> String {
        BASE64.encode(cbc_mode::seal(&self.0, plain))
    }

    pub fn open(&self, data: &str) -> Result<Vec<u8>, CryptoError> {
        cbc_mode::open_base64(&self.0, data)
    }
}

impl fmt::Debug for SessionKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionKey(..)")
    }
}
