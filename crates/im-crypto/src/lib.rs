//! The ciphers of docs/protocol/envelope.md and docs/protocol/realtime.md. No I/O.

pub mod archive;
pub mod attached;
pub mod backup;
mod cbc_mode;
mod curve;
mod frame;
mod password;
mod request;
mod session;
pub mod signal;
pub mod transfer;

use std::fmt;

pub use curve::KeyPair;
pub use frame::{MAX_INFLATED, open_frame};
pub use password::{random_salt, seal_password};
pub use request::{RequestCipher, sign};
pub use session::SessionKey;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoError {
    /// Damaged data, or the wrong key.
    Malformed,
    MissingKey,
    TooLarge,
    UnknownScheme(u8),
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("damaged data or wrong key"),
            Self::MissingKey => f.write_str("encrypted data arrived before its key"),
            Self::TooLarge => f.write_str("data is larger than allowed"),
            Self::UnknownScheme(n) => write!(f, "unknown encryption scheme {n}"),
        }
    }
}

impl std::error::Error for CryptoError {}

fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}
