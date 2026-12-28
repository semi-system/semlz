//! The ciphers of docs/protocol/transfer.md: messages that the phone hands over.

use chacha20::ChaCha20;
use chacha20::cipher::{KeyIvInit, StreamCipher};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

use crate::CryptoError;
/// One pair for a whole transfer, and another one for each request.
pub use crate::curve::KeyPair as TransferKey;
use crate::curve::{KIND, Key, verify};

const VERSION: u8 = 1;
const SALT: usize = 32;
const NONCE: usize = 12;
const TAG: usize = 16;
/// Salt, version, one-time key, nonce, and the seed with its tag.
const SEALED_SEED: usize = SALT + 1 + 32 + NONCE + 32 + TAG;

/// Opens the pieces of one request, after the piece with the keys has been read.
pub struct TransferSession {
    id: Key,
    key: Zeroizing<Key>,
    number: u64,
}

impl TransferSession {
    /// Reads the piece that the phone sealed for us, and what else is in it, which may be nothing.
    /// `ours` is the key of the transfer and `once` the one of the request.
    pub fn open(
        piece: &[u8],
        ours: &TransferKey,
        once: &TransferKey,
    ) -> Result<(Self, Vec<u8>), CryptoError> {
        let envelope = Envelope::read(piece)?;
        let id = session_id(&envelope.sender, &ours.public, &once.public);
        // Neither of them is a secret.
        if envelope.session_id != id {
            return Err(CryptoError::Malformed);
        }
        let mut signed = vec![6, 3];
        signed.extend(envelope.number.to_le_bytes());
        signed.extend(envelope.seed);
        verify(&envelope.sender, &signed, envelope.signature)?;

        let (salt, rest) = envelope.seed.split_at(SALT);
        let (version, rest) = rest.split_at(1);
        let (fleeting, sealed) = rest.split_at(32);
        if version != [VERSION] {
            return Err(CryptoError::UnknownScheme(version[0]));
        }
        let fleeting: Key = fleeting.try_into().map_err(|_| CryptoError::Malformed)?;
        let (first, second) = marks(envelope.number);
        let mut secret = Sha256::new();
        secret.update(once.agree(&envelope.sender)?);
        secret.update(ours.agree(&envelope.sender)?);
        secret.update(once.agree(&fleeting)?);
        let secret = Zeroizing::new(Key::from(secret.finalize()));
        let purpose = [
            &[VERSION][..],
            &envelope.sender,
            &ours.public,
            &once.public,
            &fleeting,
            &first,
        ];
        let key = derive(&[0; 32], &*secret, &purpose.concat())?;
        let seed = unseal(&key, sealed, b"\x01ZaloTrustedSync")?;
        let key = derive(salt, &seed, b"ZaloSyncKey")?;
        let beside = [&id[..], &second, &[VERSION]].concat();
        let extra = unseal(&key, envelope.data, &beside)?;
        let session = Self {
            id,
            key,
            number: envelope.number,
        };
        Ok((session, extra.to_vec()))
    }

    /// Opens a piece with messages.
    pub fn read(&self, piece: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let (salt, sealed) = piece.split_at_checked(SALT).ok_or(CryptoError::Malformed)?;
        let key = derive(salt, &*self.key, b"ZaloSyncMsgSecure")?;
        let number = self.number.to_le_bytes();
        let beside = [&self.id[..], &number, &[VERSION], salt].concat();
        Ok(unseal(&key, sealed, &beside)?.to_vec())
    }
}

/// A file is a list of pieces, each after its length.
pub fn pieces(file: &[u8]) -> Result<Vec<&[u8]>, CryptoError> {
    let mut pieces = Vec::new();
    let mut rest = file;
    while !rest.is_empty() {
        let (length, after) = rest.split_first_chunk().ok_or(CryptoError::Malformed)?;
        let length = u32::from_le_bytes(*length) as usize;
        let (piece, after) = after
            .split_at_checked(length)
            .ok_or(CryptoError::Malformed)?;
        pieces.push(piece);
        rest = after;
    }
    Ok(pieces)
}

struct Envelope<'a> {
    session_id: &'a [u8],
    seed: &'a [u8],
    signature: &'a [u8; 64],
    sender: Key,
    data: &'a [u8],
    number: u64,
}

impl<'a> Envelope<'a> {
    fn read(piece: &'a [u8]) -> Result<Self, CryptoError> {
        let mut texts: [&[u8]; 6] = [&[]; 6];
        let mut numbers = [0; 8];
        for field in fields(piece) {
            match field? {
                (place @ 1..=5, Field::Bytes(bytes)) => texts[place as usize] = bytes,
                (place @ 6..=7, Field::Number(number)) => numbers[place as usize] = number,
                _ => {}
            }
        }
        let [_, session_id, seed, signature, sender, data] = texts;
        if numbers[6] != u64::from(VERSION) || seed.len() != SEALED_SEED {
            return Err(CryptoError::Malformed);
        }
        let sender = match sender {
            [KIND, key @ ..] if key.len() == 32 => key,
            key => key,
        };
        Ok(Self {
            session_id,
            seed,
            signature: signature.try_into().map_err(|_| CryptoError::Malformed)?,
            sender: sender.try_into().map_err(|_| CryptoError::Malformed)?,
            data,
            number: numbers[7],
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field<'a> {
    Number(u64),
    /// Text, bytes, or another record.
    Bytes(&'a [u8]),
}

/// The numbered fields of a record in the form of protocol buffers. Ends with an error if it is damaged.
pub fn fields(record: &[u8]) -> impl Iterator<Item = Result<(u64, Field<'_>), CryptoError>> {
    let mut rest = record;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let field = next_field(&mut rest);
        if field.is_none() {
            rest = &[];
        }
        Some(field.ok_or(CryptoError::Malformed))
    })
}

fn next_field<'a>(rest: &mut &'a [u8]) -> Option<(u64, Field<'a>)> {
    let head = varint(rest)?;
    let mut take = |count: usize| {
        let (bytes, after) = rest.split_at_checked(count)?;
        *rest = after;
        Some(bytes)
    };
    let field = match head & 7 {
        0 => Field::Number(varint(rest)?),
        1 => Field::Bytes(take(8)?),
        5 => Field::Bytes(take(4)?),
        2 => {
            let count = usize::try_from(varint(rest)?).ok()?;
            let (bytes, after) = rest.split_at_checked(count)?;
            *rest = after;
            Field::Bytes(bytes)
        }
        _ => return None,
    };
    Some((head >> 3, field))
}

fn varint(rest: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for shift in (0..64).step_by(7) {
        let (byte, after) = rest.split_first()?;
        *rest = after;
        number |= u64::from(byte & 0x7f).checked_shl(shift)?;
        if byte & 0x80 == 0 {
            return Some(number);
        }
    }
    None
}

fn session_id(sender: &Key, ours: &Key, once: &Key) -> Key {
    let mut hash = Sha256::new();
    for key in [sender, ours, once] {
        hash.update(key);
    }
    hash.finalize().into()
}

fn derive(salt: &[u8], secret: &[u8], purpose: &[u8]) -> Result<Zeroizing<Key>, CryptoError> {
    let mut key = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(Some(salt), secret)
        .expand(purpose, &mut *key)
        .map_err(|_| CryptoError::Malformed)?;
    Ok(key)
}

/// `sealed` begins with the nonce.
fn unseal(key: &Key, sealed: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let (nonce, msg) = sealed
        .split_first_chunk::<NONCE>()
        .ok_or(CryptoError::Malformed)?;
    ChaCha20Poly1305::new(key.into())
        .decrypt(nonce.into(), Payload { msg, aad })
        .map(Zeroizing::new)
        .map_err(|_| CryptoError::Malformed)
}

/// Two marks that both sides work out of the number of the session.
fn marks(number: u64) -> ([u8; 8], [u8; 8]) {
    let mut state = number;
    let mut key = [0; 32];
    for part in key.as_chunks_mut::<4>().0 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(11_634_580_027_462_260_723);
        let mixed = (((state >> 18) ^ state) >> 27) as u32;
        *part = mixed.rotate_right((state >> 59) as u32).to_le_bytes();
    }
    let mut stream = [0; 16];
    ChaCha20::new(&key.into(), &[0; NONCE].into()).apply_keystream(&mut stream);
    key.zeroize();
    let (mut first, mut second) = ([0; 8], [0; 8]);
    first.copy_from_slice(&stream[..8]);
    second.copy_from_slice(&stream[8..]);
    (first, second)
}

/// The other way round: fields of a record, at their places.
pub mod records {
    pub fn varint(mut number: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        while number >= 0x80 {
            bytes.push(number as u8 | 0x80);
            number >>= 7;
        }
        bytes.push(number as u8);
        bytes
    }

    pub fn number(place: u64, value: u64) -> Vec<u8> {
        [varint(place << 3), varint(value)].concat()
    }

    pub fn bytes(place: u64, value: &[u8]) -> Vec<u8> {
        [
            varint(place << 3 | 2),
            varint(value.len() as u64),
            value.to_vec(),
        ]
        .concat()
    }
}

/// The side of the phone, for tests.
#[cfg(feature = "test-support")]
pub mod phone {
    use super::*;
    use crate::curve::sign;

    pub use super::records::{bytes, number, varint};

    fn seal(key: &Key, msg: &[u8], aad: &[u8]) -> Vec<u8> {
        let nonce = [9; NONCE];
        let sealed = ChaCha20Poly1305::new(key.into()).encrypt(&nonce.into(), Payload { msg, aad });
        [&nonce[..], &sealed.expect("room")].concat()
    }

    /// With its length before it, as in a file.
    pub fn piece(bytes: &[u8]) -> Vec<u8> {
        let length = u32::try_from(bytes.len()).expect("a small piece");
        [&length.to_le_bytes()[..], bytes].concat()
    }

    /// The piece with the keys, and what opens the others. The public keys are those of the computer.
    pub fn begin(ours: &[u8], once: &[u8], extra: &[u8]) -> (Vec<u8>, TransferSession) {
        let key = |bytes: &[u8]| Key::try_from(&bytes[1..]).expect("a public key");
        let (ours, once) = (key(ours), key(once));
        let (me, fleeting) = (
            TransferKey::from_secret([3; 32]),
            TransferKey::from_secret([4; 32]),
        );
        let number = 0x1234_5678_9abc_def0;
        let id = session_id(&me.public, &ours, &once);
        let (first, second) = marks(number);
        let mut secret = Sha256::new();
        for shared in [me.agree(&once), me.agree(&ours), fleeting.agree(&once)] {
            secret.update(shared.expect("good keys"));
        }
        let purpose = [
            &[VERSION][..],
            &me.public,
            &ours,
            &once,
            &fleeting.public,
            &first,
        ];
        let wrap = derive(&[0; 32], &secret.finalize(), &purpose.concat()).expect("a key");
        let (salt, seed) = ([5; SALT], [6; 32]);
        let sealed = seal(&wrap, &seed, b"\x01ZaloTrustedSync");
        let seed_part = [&salt[..], &[VERSION], &fleeting.public, &sealed].concat();
        let signed = [&[6, 3][..], &number.to_le_bytes(), &seed_part].concat();
        let key = derive(&salt, &seed, b"ZaloSyncKey").expect("a key");
        let data = seal(&key, extra, &[&id[..], &second, &[VERSION]].concat());
        let piece = [
            bytes(1, &id),
            bytes(2, &seed_part),
            bytes(3, &sign(&me, &signed).expect("chance")),
            bytes(4, &me.public()),
            bytes(5, &data),
            super::phone::number(6, 1),
            super::phone::number(7, number),
        ];
        let session = TransferSession { id, key, number };
        (piece.concat(), session)
    }

    pub fn write(session: &TransferSession, message: &[u8]) -> Vec<u8> {
        let salt = [8; SALT];
        let key = derive(&salt, &*session.key, b"ZaloSyncMsgSecure").expect("a key");
        let number = session.number.to_le_bytes();
        let beside = [&session.id[..], &number, &[VERSION], &salt].concat();
        [&salt[..], &seal(&key, message, &beside)].concat()
    }
}
