use std::time::{SystemTime, UNIX_EPOCH};

use im_transport::DeviceIdentity;
use md5::{Digest, Md5};

/// A new computer in the eyes of the server.
///
/// # Panics
/// If the operating system cannot provide random bytes.
pub fn new_identity(user_agent: &str) -> DeviceIdentity {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).expect("operating system random source failed");
    bytes[6] = bytes[6] & 0x0f | 0x40; // UUID version 4,
    bytes[8] = bytes[8] & 0x3f | 0x80; // of the standard variant.
    let uuid = hex(&bytes);
    let hash = hex(&Md5::digest(user_agent));
    DeviceIdentity {
        device_id: format!(
            "{}-{}-{}-{}-{}-{hash}",
            &uuid[..8],
            &uuid[8..12],
            &uuid[12..16],
            &uuid[16..20],
            &uuid[20..]
        ),
        first_launch_ms: now_ms(),
    }
}

pub(crate) fn now_ms() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
