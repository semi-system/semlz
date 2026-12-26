use std::collections::BTreeMap;
use std::fmt;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use md5::{Digest, Md5};
use zeroize::Zeroizing;

use crate::{CryptoError, cbc_mode, hex_upper};

const STATIC_KEY: &[u8; 32] = b"3FC4F0D2AB50057BCE0D90D9187A22B1";

/// Protects one request made before a session exists, and its reply.
pub struct RequestCipher {
    /// Which computer asks, sealed with the static key. Sent as `zcid`.
    requester: String,
    /// Different for every request. Sent as `zcid_ext`.
    nonce: String,
    key: Zeroizing<Vec<u8>>,
}

impl RequestCipher {
    /// `nonce` should come from [`Self::random_nonce`] and be used for one request only.
    pub fn new(api_type: u32, device_id: &str, first_launch_ms: i64, nonce: &str) -> Self {
        let identity = format!("{api_type},{device_id},{first_launch_ms}");
        let requester = hex_upper(&cbc_mode::seal(STATIC_KEY, identity.as_bytes()));
        Self::from_parts(&requester, nonce)
    }

    /// Rebuilds the cipher from the parts that travel with a request, as the server does.
    pub fn from_parts(requester: &str, nonce: &str) -> Self {
        let hash = hex_upper(&Md5::digest(nonce));

        // Both are ASCII and long enough: 32 digits, and at least one 16-byte block as 32 digits.
        let hash_even = hash.bytes().step_by(2).take(8);
        let id_even = requester.bytes().step_by(2).take(12);
        let id_odd = requester.bytes().skip(1).step_by(2).rev().take(12);
        let key = Zeroizing::new(hash_even.chain(id_even).chain(id_odd).collect());

        Self {
            requester: requester.to_owned(),
            nonce: nonce.to_owned(),
            key,
        }
    }

    /// # Panics
    /// If the operating system cannot provide random bytes.
    pub fn random_nonce() -> String {
        let mut bytes = [0; 6];
        getrandom::fill(&mut bytes).expect("operating system random source failed");
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn requester(&self) -> &str {
        &self.requester
    }

    pub fn nonce(&self) -> &str {
        &self.nonce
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
