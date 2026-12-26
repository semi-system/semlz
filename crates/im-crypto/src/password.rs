use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::{cbc_mode, hex_upper};

const LABEL: &str = "9fc5vEW3";

/// Encodes a password the way the service expects it. This hides nothing from someone who can read
/// the request, because the key follows from the other fields; only HTTPS protects it.
pub fn seal_password(phone: &str, device_id: &str, salt: &str, password: &str) -> String {
    let hash = hex_upper(&Sha256::digest(format!(
        "{LABEL}-{phone}-{device_id}-{salt}"
    )));
    let even = hash.bytes().step_by(2).take(16);
    let odd = hash.bytes().skip(1).step_by(2).rev().take(16);
    let key: Vec<u8> = even.chain(odd).collect();

    let mut plain = Zeroizing::new(String::with_capacity(salt.len() + password.len()));
    plain.push_str(salt);
    plain.extend(password.chars().rev());
    BASE64.encode(cbc_mode::seal(&key, plain.as_bytes()))
}

/// Eight characters, to be used for one attempt only.
///
/// # Panics
/// If the operating system cannot provide random bytes.
pub fn random_salt() -> String {
    let mut bytes = [0; 4];
    getrandom::fill(&mut bytes).expect("operating system random source failed");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
