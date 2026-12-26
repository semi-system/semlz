use std::collections::BTreeMap;
use std::fmt;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use md5::{Digest, Md5};
use zeroize::Zeroizing;

use crate::{CryptoError, cbc_mode};

const STATIC_KEY: &[u8; 32] = b"3FC4F0D2AB50057BCE0D90D9187A22B1";

/// Protects one request made before a session exists, and its reply.
pub struct RequestCipher {
    zcid: String,
    ext: String,
    key: Zeroizing<Vec<u8>>,
}

impl RequestCipher {
    /// `ext` should come from [`Self::random_ext`] and be used for one request only.
    pub fn new(api_type: u32, device_id: &str, first_launch_ms: i64, ext: &str) -> Self {
        let identity = format!("{api_type},{device_id},{first_launch_ms}");
        let zcid = hex_upper(&cbc_mode::seal(STATIC_KEY, identity.as_bytes()));
        Self::from_parts(&zcid, ext)
    }

    /// Rebuilds the cipher from the parts that travel with a request, as the server does.
    pub fn from_parts(zcid: &str, ext: &str) -> Self {
        let hash = hex_upper(&Md5::digest(ext));

        // Both are ASCII and long enough: 32 digits, and at least one 16-byte block as 32 digits.
        let hash_even = hash.bytes().step_by(2).take(8);
        let id_even = zcid.bytes().step_by(2).take(12);
        let id_odd = zcid.bytes().skip(1).step_by(2).rev().take(12);
        let key = Zeroizing::new(hash_even.chain(id_even).chain(id_odd).collect());

        Self {
            zcid: zcid.to_owned(),
            ext: ext.to_owned(),
            key,
        }
    }

    /// # Panics
    /// If the operating system cannot provide random bytes.
    pub fn random_ext() -> String {
        let mut bytes = [0; 6];
        getrandom::fill(&mut bytes).expect("operating system random source failed");
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn zcid(&self) -> &str {
        &self.zcid
    }

    pub fn ext(&self) -> &str {
        &self.ext
    }

    pub fn seal(&self, json: &str) -> String {
        BASE64.encode(cbc_mode::seal(&self.key, json.as_bytes()))
    }

    pub fn open(&self, data: &str) -> Result<Vec<u8>, CryptoError> {
        cbc_mode::open_base64(&self.key, data)
    }
}

impl fmt::Debug for RequestCipher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RequestCipher(..)")
    }
}

/// `tag` is the endpoint's name in lower case without dashes.
pub fn sign(tag: &str, params: &BTreeMap<String, String>) -> String {
    let mut hash = Md5::new();
    hash.update("zsecure");
    hash.update(tag);
    params.values().for_each(|value| hash.update(value));
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}
