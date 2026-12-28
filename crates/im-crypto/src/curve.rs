//! Keys for agreements between two sides, and signatures with them.

use curve25519_dalek::edwards::{CompressedEdwardsY, EdwardsPoint};
use curve25519_dalek::montgomery::MontgomeryPoint;
use curve25519_dalek::scalar::Scalar;
use sha2::{Digest, Sha512};
use zeroize::Zeroizing;

use crate::CryptoError;

/// Stands before every public key.
pub(crate) const KIND: u8 = 5;

pub(crate) type Key = [u8; 32];

/// Both halves of a key for agreements.
pub struct KeyPair {
    secret: Zeroizing<Key>,
    pub(crate) public: Key,
}

impl KeyPair {
    pub fn random() -> Result<Self, CryptoError> {
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(|_| CryptoError::MissingKey)?;
        Ok(Self::from_secret(secret))
    }

    pub fn from_secret(secret: Key) -> Self {
        let public = MontgomeryPoint::mul_base_clamped(secret).to_bytes();
        Self {
            secret: Zeroizing::new(secret),
            public,
        }
    }

    /// The same key once more, for work on another thread.
    #[must_use]
    pub fn again(&self) -> Self {
        Self {
            secret: self.secret.clone(),
            public: self.public,
        }
    }

    /// With the mark of its kind before it, as others want it.
    pub fn public(&self) -> [u8; 33] {
        let mut whole = [KIND; 33];
        whole[1..].copy_from_slice(&self.public);
        whole
    }

    /// Fails for keys that would lead to the same secret for everyone.
    pub(crate) fn agree(&self, other: &Key) -> Result<Zeroizing<Key>, CryptoError> {
        let shared = Zeroizing::new(MontgomeryPoint(*other).mul_clamped(*self.secret).to_bytes());
        if shared.iter().all(|byte| *byte == 0) {
            return Err(CryptoError::Malformed);
        }
        Ok(shared)
    }
}

impl KeyPair {
    /// To keep it where nobody else can read it.
    pub fn secret(&self) -> &[u8; 32] {
        &self.secret
    }
}

/// Takes the mark of its kind away.
pub(crate) fn read_public(marked: &[u8]) -> Result<Key, CryptoError> {
    match marked.split_first() {
        Some((&KIND, key)) => key.try_into().map_err(|_| CryptoError::Malformed),
        _ => Err(CryptoError::Malformed),
    }
}

/// The other side of [`verify`].
pub(crate) fn sign(key: &KeyPair, message: &[u8]) -> Result<[u8; 64], CryptoError> {
    let mut secret = *key.secret;
    secret[0] &= 248;
    secret[31] = (secret[31] & 63) | 64;
    let secret = Zeroizing::new(Scalar::from_bytes_mod_order(secret));
    let point = EdwardsPoint::mul_base(&secret);
    let sign = point.compress().to_bytes()[31] & 0x80;
    let mut chance = Zeroizing::new([0; 64]);
    getrandom::fill(&mut *chance).map_err(|_| CryptoError::MissingKey)?;
    let random = Zeroizing::new(Scalar::from_bytes_mod_order_wide(&chance));
    let commitment = EdwardsPoint::mul_base(&random).compress().to_bytes();
    let answer = *random + challenge(&commitment, &point, message) * *secret;
    let mut signature = [0; 64];
    signature[..32].copy_from_slice(&commitment);
    signature[32..].copy_from_slice(&answer.to_bytes());
    signature[63] |= sign;
    Ok(signature)
}

/// A signature with a key that is otherwise for agreements: XEdDSA, as Signal describes it. The sign of
/// the point is in the last bit.
pub(crate) fn verify(
    signer: &Key,
    message: &[u8],
    signature: &[u8; 64],
) -> Result<(), CryptoError> {
    let check = || {
        let (commitment, mut answer) = split(signature);
        let point = MontgomeryPoint(*signer).to_edwards(answer[31] >> 7)?;
        answer[31] &= 0x7f;
        let answer = Option::<Scalar>::from(Scalar::from_canonical_bytes(answer))?;
        let committed = CompressedEdwardsY(commitment).decompress()?;
        if point.is_small_order() || committed.is_small_order() {
            return None;
        }
        let challenge = challenge(&commitment, &point, message);
        (EdwardsPoint::mul_base(&answer) == committed + point * challenge).then_some(())
    };
    check().ok_or(CryptoError::Malformed)
}

fn split(signature: &[u8; 64]) -> (Key, Key) {
    let (mut first, mut second) = ([0; 32], [0; 32]);
    first.copy_from_slice(&signature[..32]);
    second.copy_from_slice(&signature[32..]);
    (first, second)
}

fn challenge(commitment: &Key, point: &EdwardsPoint, message: &[u8]) -> Scalar {
    let mut hash = Sha512::new();
    hash.update(commitment);
    hash.update(point.compress().to_bytes());
    hash.update(message);
    Scalar::from_bytes_mod_order_wide(&hash.finalize().into())
}
