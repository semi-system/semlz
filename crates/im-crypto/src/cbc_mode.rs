use aes::{Aes128, Aes256};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};

use crate::CryptoError;

/// The protocol always starts from an all-zero vector.
const IV: [u8; 16] = [0; 16];

/// # Panics
/// If the key is not 16 or 32 bytes long; callers hold keys of a checked length.
pub(crate) fn seal(key: &[u8], plain: &[u8]) -> Vec<u8> {
    if key.len() == 16 {
        cbc::Encryptor::<Aes128>::new_from_slices(key, &IV)
            .expect("checked key length")
            .encrypt_padded_vec_mut::<Pkcs7>(plain)
    } else {
        cbc::Encryptor::<Aes256>::new_from_slices(key, &IV)
            .expect("checked key length")
            .encrypt_padded_vec_mut::<Pkcs7>(plain)
    }
}

pub(crate) fn open_base64(key: &[u8], data: &str) -> Result<Vec<u8>, CryptoError> {
    let data = BASE64
        .decode(data.trim())
        .map_err(|_| CryptoError::Malformed)?;
    let plain = if key.len() == 16 {
        cbc::Decryptor::<Aes128>::new_from_slices(key, &IV)
            .expect("checked key length")
            .decrypt_padded_vec_mut::<Pkcs7>(&data)
    } else {
        cbc::Decryptor::<Aes256>::new_from_slices(key, &IV)
            .expect("checked key length")
            .decrypt_padded_vec_mut::<Pkcs7>(&data)
    };
    plain.map_err(|_| CryptoError::Malformed)
}
