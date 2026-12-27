//! What a phone with Android hands over: one encrypted file with a database for each conversation. See "Phones
//! with Android" in docs/protocol/transfer.md.

use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::ops::ControlFlow;

use aes::cipher::{BlockDecryptMut, KeyIvInit, block_padding::NoPadding};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use lzma_rust2::XzReader;
use md5::{Digest, Md5};
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey};
use rsa::{Pkcs1v15Encrypt, PrivateKey, PublicKey};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::{CryptoError, hex_upper};

const BITS: usize = 2048;
/// Every piece of the file is encrypted anew.
const PIECE: usize = 65_536;
const BLOCK: usize = 16;
const MAGIC: &[u8] = b"ZDB4.0\0";
/// After the magic and seven bytes of which nobody knows what they mean.
const HEAD: usize = 14;
const MOST_FILES: usize = 100_000;
const LONGEST_NAME: usize = 1024;

/// The phone encrypts for this one. It should stay the same, or the phone takes us for another computer.
pub struct ArchiveKey(PrivateKey);

impl ArchiveKey {
    /// Takes about a second.
    pub fn random() -> Result<Self, CryptoError> {
        let key = PrivateKey::new(&mut getrandom::SysRng, BITS);
        key.map(Self).map_err(|_| CryptoError::MissingKey)
    }

    /// To be kept somewhere safe.
    pub fn to_text(&self) -> Result<Zeroizing<String>, CryptoError> {
        let key = self.0.to_pkcs8_der().map_err(|_| CryptoError::Malformed)?;
        Ok(Zeroizing::new(BASE64.encode(key.as_bytes())))
    }

    pub fn from_text(text: &str) -> Result<Self, CryptoError> {
        let bytes = BASE64.decode(text).map_err(|_| CryptoError::Malformed)?;
        let bytes = Zeroizing::new(bytes);
        let key = PrivateKey::from_pkcs8_der(&bytes);
        key.map(Self).map_err(|_| CryptoError::Malformed)
    }

    /// As the phone wants it.
    pub fn public(&self) -> Result<String, CryptoError> {
        let key = PublicKey::from(&self.0).to_public_key_der();
        let key = key.map_err(|_| CryptoError::Malformed)?;
        Ok(BASE64.encode(key.as_bytes()))
    }

    /// `key` and `checksum` came with the address of the file. The checksum may be empty.
    pub fn open(
        &self,
        key: &str,
        checksum: &str,
        mut file: Vec<u8>,
    ) -> Result<Archive, CryptoError> {
        if !checksum.is_empty() && !matches(&file, checksum) {
            return Err(CryptoError::Malformed);
        }
        let sealed = BASE64.decode(key).map_err(|_| CryptoError::Malformed)?;
        let secret = self.0.decrypt(Pkcs1v15Encrypt, &sealed);
        let secret = Zeroizing::new(secret.map_err(|_| CryptoError::Malformed)?);
        let secret = secret.get(..BLOCK).ok_or(CryptoError::Malformed)?;
        // The letters of the number are the key, not the number itself.
        let letters = Zeroizing::new(hex_upper(secret));
        for piece in file.chunks_mut(PIECE) {
            // What does not fill a block at the end is as it was.
            let whole = piece.len() - piece.len() % BLOCK;
            let cipher =
                cbc::Decryptor::<aes::Aes256>::new_from_slices(letters.as_bytes(), &[0; BLOCK]);
            let cipher = cipher.map_err(|_| CryptoError::Malformed)?;
            cipher
                .decrypt_padded_mut::<NoPadding>(&mut piece[..whole])
                .map_err(|_| CryptoError::Malformed)?;
        }
        Archive::read(file)
    }
}

/// Some phones say MD5, others SHA-256.
fn matches(file: &[u8], checksum: &str) -> bool {
    let checksum = checksum.trim().to_uppercase();
    match checksum.len() {
        32 => hex_upper(&Md5::digest(file)) == checksum,
        64 => hex_upper(&Sha256::digest(file)) == checksum,
        _ => false,
    }
}

/// An opened file. What is in it is still packed.
pub struct Archive {
    plain: Vec<u8>,
    packed: usize,
    files: Vec<(String, usize)>,
}

impl Archive {
    fn read(plain: Vec<u8>) -> Result<Self, CryptoError> {
        if !plain.starts_with(MAGIC) {
            return Err(CryptoError::Malformed);
        }
        let mut at = HEAD;
        let files = read_names(&plain, &mut at).ok_or(CryptoError::Malformed)?;
        Ok(Self {
            plain,
            packed: at,
            files,
        })
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Unpacks one file after the other, so that never more than one is in memory. `each` gets its name, which is
    /// only a name and never to be used as a path. None may be larger than `largest`.
    pub fn unpack(
        &self,
        largest: usize,
        mut each: impl FnMut(&str, Vec<u8>) -> ControlFlow<()>,
    ) -> Result<(), CryptoError> {
        let packed = self.plain.get(self.packed..).unwrap_or_default();
        let mut reader = XzReader::new(Cursor::new(packed), false);
        for (name, size) in &self.files {
            if *size > largest {
                return Err(CryptoError::TooLarge);
            }
            let mut file = Vec::new();
            let mut part = (&mut reader).take(*size as u64);
            let read = part.read_to_end(&mut file);
            if read.ok() != Some(*size) {
                return Err(CryptoError::Malformed);
            }
            if each(name, file).is_break() {
                return Ok(());
            }
        }
        // Only at its end the packed data tells whether all of it was right.
        match reader.read(&mut [0]) {
            Ok(0) => Ok(()),
            _ => Err(CryptoError::Malformed),
        }
    }
}

fn take<'a>(plain: &'a [u8], at: &mut usize, length: usize) -> Option<&'a [u8]> {
    let end = at.checked_add(length)?;
    let part = plain.get(*at..end)?;
    *at = end;
    Some(part)
}

fn take_number(plain: &[u8], at: &mut usize) -> Option<usize> {
    let bytes = take(plain, at, 4)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(bytes)).ok()
}

/// The names of all files and their sizes.
fn read_names(plain: &[u8], at: &mut usize) -> Option<Vec<(String, usize)>> {
    let count = take_number(plain, at).filter(|count| *count <= MOST_FILES)?;
    let mut files = Vec::new();
    let mut known = HashSet::new();
    for _ in 0..count {
        let length = take_number(plain, at).filter(|length| *length <= LONGEST_NAME)?;
        let name = std::str::from_utf8(take(plain, at, length)?).ok()?;
        if !name.is_empty() && !known.insert(name) {
            return None;
        }
        files.push((name.to_owned(), take_number(plain, at)?));
    }
    Some(files)
}

/// The side of the phone, for tests.
#[cfg(feature = "test-support")]
pub mod phone {
    use std::io::Write;

    use aes::cipher::BlockEncryptMut;
    use lzma_rust2::{XzOptions, XzWriter};
    use rsa::pkcs8::DecodePublicKey;

    use super::*;

    /// The key and the file. `public` is what [`ArchiveKey::public`] gives.
    pub fn seal(public: &str, files: &[(String, Vec<u8>)]) -> (String, Vec<u8>) {
        let mut plain = [MAGIC, &[7; HEAD - MAGIC.len()]].concat();
        let number = |number: usize| u32::try_from(number).expect("small").to_be_bytes();
        plain.extend(number(files.len()));
        for (name, file) in files {
            plain.extend(number(name.len()));
            plain.extend(name.as_bytes());
            plain.extend(number(file.len()));
        }
        let mut packer = XzWriter::new(plain, XzOptions::with_preset(1)).expect("options");
        for (_, file) in files {
            packer.write_all(file).expect("memory");
        }
        let mut plain = packer.finish().expect("memory");
        // Phones leave some bytes behind the end.
        plain.extend([0; 5]);
        let secret = [0x5a; BLOCK];
        for piece in plain.chunks_mut(PIECE) {
            let whole = piece.len() - piece.len() % BLOCK;
            let cipher = cbc::Encryptor::<aes::Aes256>::new_from_slices(
                hex_upper(&secret).as_bytes(),
                &[0; BLOCK],
            );
            let cipher = cipher.expect("its length");
            cipher
                .encrypt_padded_mut::<NoPadding>(&mut piece[..whole], whole)
                .expect("whole blocks");
        }
        let public = BASE64.decode(public).expect("base64");
        let public = PublicKey::from_public_key_der(&public).expect("a public key");
        let sealed = public.encrypt(&mut getrandom::SysRng, Pkcs1v15Encrypt, &secret);
        (BASE64.encode(sealed.expect("short")), plain)
    }

    pub fn checksum(file: &[u8]) -> String {
        hex_upper(&Md5::digest(file)).to_lowercase()
    }
}
