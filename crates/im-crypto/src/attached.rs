//! Pictures and files of encrypted conversations. They lie at the service in AES-256, and their key stands behind their
//! address: see docs/plans/2026-12-28-m8-the-last-four.md.

use aes::Aes256;
use aes::cipher::{BlockCipherEncrypt, KeyInit};
use aes_gcm::aead::AeadInOut;
use aes_gcm::{Aes256Gcm, Tag};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};

use crate::CryptoError;

const NAME: &str = "e2esession=";
const IN_BLOCKS: &str = "&version=2";
const KEY: usize = 32;
const NONCE: usize = 12;
const TAG: usize = 16;
/// Films come in pieces that are opened each by itself, so that one can begin anywhere.
const BLOCK: usize = 4096;

/// The address without its key, and everything that stands for the key. `None` if there is none.
pub fn take_apart(address: &str) -> Option<(&str, &str)> {
    let at = address.find(NAME)?;
    let before = address[..at].strip_suffix(['?', '&'])?;
    let key = &address[at + NAME.len()..];
    let key = key.split('#').next().unwrap_or_default();
    (!key.is_empty()).then_some((before, key))
}

pub fn put_together(address: &str, key: &str) -> String {
    format!("{address}?{NAME}{key}")
}

/// Seals a whole file where it is, and returns its new key.
pub fn seal_file(bytes: &mut [u8]) -> Result<String, CryptoError> {
    let mut whole = [0; KEY + NONCE + TAG];
    getrandom::fill(&mut whole[..KEY + NONCE]).map_err(|_| CryptoError::Malformed)?;
    let (secret, tag) = whole.split_at_mut(KEY + NONCE);
    let cipher = Aes256Gcm::new_from_slice(&secret[..KEY]).map_err(|_| CryptoError::Malformed)?;
    let nonce: [u8; NONCE] = secret[KEY..]
        .try_into()
        .map_err(|_| CryptoError::Malformed)?;
    let proof = cipher.encrypt_inout_detached(&nonce.into(), b"", bytes.into());
    tag.copy_from_slice(&proof.map_err(|_| CryptoError::TooLarge)?);
    Ok(BASE64.encode(whole))
}

/// Opens a whole file where it is. `key` is what [`take_apart`] has found.
pub fn open_file(bytes: &mut [u8], key: &str) -> Result<(), CryptoError> {
    let malformed = |_| CryptoError::Malformed;
    if let Some(key) = key.strip_suffix(IN_BLOCKS) {
        let whole = BASE64.decode(key).map_err(|_| CryptoError::Malformed)?;
        let (secret, first) = whole.split_at_checked(KEY).ok_or(CryptoError::Malformed)?;
        let first = u128::from_be_bytes(first.try_into().map_err(malformed)?);
        let cipher = Aes256::new_from_slice(secret).map_err(|_| CryptoError::Malformed)?;
        // What does not fill a block at the end is not sealed.
        for block in bytes.as_chunks_mut::<BLOCK>().0 {
            for (n, part) in (0_u128..).zip(block.as_chunks_mut::<16>().0) {
                let mut mask = first.wrapping_add(n).to_be_bytes().into();
                cipher.encrypt_block(&mut mask);
                part.iter_mut()
                    .zip(mask)
                    .for_each(|(byte, mask)| *byte ^= mask);
            }
        }
        return Ok(());
    }
    let whole = BASE64.decode(key).map_err(|_| CryptoError::Malformed)?;
    let whole: [u8; KEY + NONCE + TAG] = whole.try_into().map_err(|_| CryptoError::Malformed)?;
    let cipher = Aes256Gcm::new_from_slice(&whole[..KEY]).map_err(|_| CryptoError::Malformed)?;
    let nonce: [u8; NONCE] = whole[KEY..KEY + NONCE].try_into().map_err(malformed)?;
    let tag: [u8; TAG] = whole[KEY + NONCE..].try_into().map_err(malformed)?;
    let opened = cipher.decrypt_inout_detached(&nonce.into(), b"", bytes.into(), &Tag::from(tag));
    opened.map_err(|_| CryptoError::Malformed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_only_opened_with_its_own_key() {
        let mut bytes = b"mot tam anh".to_vec();
        let key = seal_file(&mut bytes).unwrap();
        assert_ne!(bytes, b"mot tam anh");
        let sealed = bytes.clone();
        let other = seal_file(&mut b"x".to_vec()).unwrap();
        assert!(open_file(&mut bytes.clone(), &other).is_err());
        assert!(open_file(&mut bytes.clone(), "AAAA").is_err());
        open_file(&mut bytes, &key).unwrap();
        assert_eq!(bytes, b"mot tam anh");
        let mut changed = sealed;
        changed[0] ^= 1;
        assert!(open_file(&mut changed, &key).is_err());
    }

    /// Made with OpenSSL: a key of 32 times 1, and a counter that begins with 16 times 2.
    #[test]
    fn every_block_of_a_film_begins_anew() {
        let mut whole = [1; 48];
        whole[32..].fill(2);
        let key = BASE64.encode(whole) + IN_BLOCKS;
        let mut film = vec![0; 2 * BLOCK + 3];
        open_file(&mut film, &key).unwrap();
        assert_eq!(film[..BLOCK], film[BLOCK..2 * BLOCK]);
        assert_eq!(film[2 * BLOCK..], [0; 3]);
        assert_eq!(film[..16], FIRST);
        assert_eq!(film[4080..4096], LAST);
        assert!(open_file(&mut film, IN_BLOCKS).is_err());
    }

    #[test]
    fn the_key_stands_behind_the_address() {
        let address = put_together("https://f.zdn.vn/a.jpg", "a+/=");
        assert_eq!(address, "https://f.zdn.vn/a.jpg?e2esession=a+/=");
        assert_eq!(
            take_apart(&address),
            Some(("https://f.zdn.vn/a.jpg", "a+/="))
        );
        let film = "https://f.zdn.vn/a?x=1&e2esession=ab==&version=2#t";
        assert_eq!(
            take_apart(film),
            Some(("https://f.zdn.vn/a?x=1", "ab==&version=2"))
        );
        for none in [
            "https://f.zdn.vn/a.jpg",
            "https://f.zdn.vn/a?e2esession=",
            "https://f.zdn.vn/xe2esession=1",
        ] {
            assert_eq!(take_apart(none), None, "{none}");
        }
    }

    const FIRST: [u8; 16] = [
        0x62, 0xae, 0x12, 0xf3, 0x24, 0xbf, 0xea, 0x08, 0xd5, 0xf6, 0x75, 0xb5, 0x13, 0x02, 0x6b,
        0xbf,
    ];
    const LAST: [u8; 16] = [
        0x67, 0xfd, 0x41, 0x18, 0x4a, 0xc2, 0x7c, 0xf0, 0x21, 0x99, 0x57, 0xeb, 0xe8, 0x30, 0x42,
        0x98,
    ];
}
