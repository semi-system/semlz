use std::borrow::Cow;
use std::io::Read;

use aes::{Aes128, Aes256};
use aes_gcm::AesGcm;
use aes_gcm::aead::consts::U16;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};

use crate::CryptoError;

/// The largest body a frame may expand to.
pub const MAX_INFLATED: usize = 16 * 1024 * 1024;

const IV_LEN: usize = 16;
const AAD_LEN: usize = 16;
const TAG_LEN: usize = 16;

/// Opens the `data` of a WebSocket frame. `encrypt` is the scheme the frame names.
pub fn open_frame(key: Option<&[u8]>, encrypt: u8, data: &str) -> Result<Vec<u8>, CryptoError> {
    let decrypted = || decrypt(key.ok_or(CryptoError::MissingKey)?, data);
    match encrypt {
        0 => Ok(data.as_bytes().to_vec()),
        1 => inflate(&decode(data)?),
        2 => inflate(&decrypted()?),
        3 => decrypted(),
        other => Err(CryptoError::UnknownScheme(other)),
    }
}

fn decrypt(key: &[u8], data: &str) -> Result<Vec<u8>, CryptoError> {
    let data = decode(data)?;
    if data.len() < IV_LEN + AAD_LEN + TAG_LEN {
        return Err(CryptoError::Malformed);
    }
    let (iv, rest) = data.split_at(IV_LEN);
    let (aad, msg) = rest.split_at(AAD_LEN);
    let iv = iv.try_into().map_err(|_| CryptoError::Malformed)?;
    let payload = Payload { msg, aad };
    match key.len() {
        16 => AesGcm::<Aes128, U16>::new_from_slice(key).map(|key| key.decrypt(iv, payload)),
        32 => AesGcm::<Aes256, U16>::new_from_slice(key).map(|key| key.decrypt(iv, payload)),
        _ => return Err(CryptoError::Malformed),
    }
    .map_err(|_| CryptoError::Malformed)?
    .map_err(|_| CryptoError::Malformed)
}

/// Base64, in which the server sometimes percent-encodes `+`, `/` and `=`.
fn decode(data: &str) -> Result<Vec<u8>, CryptoError> {
    let data = if data.contains('%') {
        let plain = data
            .replace("%2B", "+")
            .replace("%2b", "+")
            .replace("%2F", "/")
            .replace("%2f", "/")
            .replace("%3D", "=")
            .replace("%3d", "=");
        Cow::Owned(plain)
    } else {
        Cow::Borrowed(data)
    };
    BASE64
        .decode(data.trim())
        .map_err(|_| CryptoError::Malformed)
}

fn inflate(data: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if data.starts_with(&[0x1f, 0x8b]) {
        return read_limited(GzDecoder::new(data));
    }
    // A zlib header is not a certain sign, so raw deflate is tried when it does not hold up.
    match read_limited(ZlibDecoder::new(data)) {
        Err(CryptoError::Malformed) => read_limited(DeflateDecoder::new(data)),
        result => result,
    }
}

fn read_limited(reader: impl Read) -> Result<Vec<u8>, CryptoError> {
    let mut plain = Vec::new();
    match reader.take(MAX_INFLATED as u64 + 1).read_to_end(&mut plain) {
        Ok(size) if size > MAX_INFLATED => Err(CryptoError::TooLarge),
        Ok(0) => Err(CryptoError::Malformed),
        Ok(_) => Ok(plain),
        Err(_) => Err(CryptoError::Malformed),
    }
}
