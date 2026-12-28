//! Sessions between two devices for end-to-end encrypted conversations: the Double Ratchet with X3DH, as Signal has
//! published them, in the form of version 3. The service only gives other names to the purposes of its keys.
//!
//! Whoever writes first takes a [`Bundle`] of the other side from the server and begins a [`Session`]. The other side
//! begins its own from the first message. After that every message has a key of its own, which is used once.

use aes::Aes256;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::CryptoError;
use crate::curve::{KIND, Key, KeyPair, read_public, sign, verify};
use crate::transfer::records::{bytes, number};
use crate::transfer::{Field, fields};

const FIRST: &[u8] = b"ZaloText";
const TURN: &[u8] = b"ZaloRatchet";
const MESSAGE: &[u8] = b"ZaloMessageKeys";

/// Written by version 3, and readable for it.
const VERSION: u8 = 0x33;
const PROOF: usize = 8;
/// Messages that may be missing before one that arrives.
const MOST_MISSING: u32 = 2000;
/// Keys for them that are kept, of one direction.
const MOST_KEPT: usize = 2000;
const MOST_CHAINS: usize = 5;
/// Sessions that were replaced, in case something of them is still on its way.
const MOST_OLD: usize = 20;

/// What this device is known by.
pub struct Identity {
    pub keys: KeyPair,
    /// Tells apart what the same device was before and after it was set up again.
    pub registration: u32,
}

/// A key that lies at the server until somebody uses it.
pub struct PreKey {
    pub id: u32,
    pub keys: KeyPair,
}

/// What the server hands out about a device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bundle {
    pub registration: u32,
    pub identity: [u8; 33],
    pub signed: (u32, [u8; 33]),
    pub signature: [u8; 64],
    /// Each only once. There may be none left.
    pub once: Option<(u32, [u8; 33])>,
}

/// Finds the keys of ours that a first message names.
pub trait PreKeys {
    fn signed(&self, id: u32) -> Option<KeyPair>;
    fn once(&self, id: u32) -> Option<KeyPair>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Usual,
    /// The other side can begin a session with it.
    First,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed {
    pub kind: Kind,
    pub bytes: Vec<u8>,
}

impl Sealed {
    /// The number before the bytes, as messages have it.
    pub fn number(&self) -> u8 {
        match self.kind {
            Kind::Usual => 1,
            Kind::First => 3,
        }
    }
}

/// What was opened, and the one-time key of ours that must not be used again.
#[derive(Debug, PartialEq, Eq)]
pub struct Opened {
    pub plain: Zeroizing<Vec<u8>>,
    pub used: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Pair {
    secret: Key,
    public: Key,
}

impl Pair {
    fn of(keys: &KeyPair) -> Self {
        Self {
            secret: *keys.secret(),
            public: keys.public,
        }
    }

    fn keys(&self) -> KeyPair {
        KeyPair::from_secret(self.secret)
    }
}

/// Keys that follow from each other, for one direction.
#[derive(Clone, Serialize, Deserialize)]
struct Chain {
    /// `None` once the other side has moved on, when only the kept ones are good.
    key: Option<Key>,
    next: u32,
    /// Of messages that have not arrived.
    kept: Vec<(u32, Key)>,
}

impl Chain {
    fn new(key: Key) -> Self {
        Self {
            key: Some(key),
            next: 0,
            kept: Vec::new(),
        }
    }

    fn step(&mut self) -> Result<(u32, Key), CryptoError> {
        let key = self.key.ok_or(CryptoError::Malformed)?;
        let place = self.next;
        self.next = place.checked_add(1).ok_or(CryptoError::Malformed)?;
        self.key = Some(*mac(&key, &[2]));
        Ok((place, *mac(&key, &[1])))
    }

    /// Keeps the keys of everything before `place`.
    fn skip_to(&mut self, place: u32) -> Result<(), CryptoError> {
        if self.key.is_none() || place <= self.next {
            return Ok(());
        }
        if place - self.next > MOST_MISSING {
            return Err(CryptoError::TooLarge);
        }
        while self.next < place {
            let kept = self.step()?;
            self.kept.push(kept);
        }
        let over = self.kept.len().saturating_sub(MOST_KEPT);
        self.kept.drain(..over);
        Ok(())
    }

    fn take(&mut self, place: u32) -> Result<Key, CryptoError> {
        if place < self.next {
            let at = self.kept.iter().position(|(kept, _)| *kept == place);
            // Whatever has been opened once cannot be opened again.
            return at
                .map(|at| self.kept.remove(at).1)
                .ok_or(CryptoError::Malformed);
        }
        self.skip_to(place)?;
        Ok(self.step()?.1)
    }
}

/// What the other side needs until it has answered.
#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    signed: u32,
    once: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize)]
struct State {
    theirs: Key,
    /// The key that whoever began it made for it, which names the session.
    base: Key,
    root: Key,
    ours: Pair,
    turned_to: Key,
    previous: u32,
    sending: Option<Chain>,
    receiving: Vec<(Key, Chain)>,
    pending: Option<Pending>,
}

/// Everything between this device and another one. What it keeps are secrets.
#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    /// Of the other side.
    registration: u32,
    now: State,
    old: Vec<State>,
}

impl Session {
    /// Begins one with a device that may not even be there. Refuses a bundle that the other side has not signed.
    pub fn begin(us: &Identity, them: &Bundle) -> Result<Self, CryptoError> {
        let theirs = read_public(&them.identity)?;
        let signed = read_public(&them.signed.1)?;
        verify(&theirs, &them.signed.1, &them.signature)?;
        let once = them.once.as_ref().map(|(_, key)| read_public(key));
        let once = once.transpose()?;
        let base = KeyPair::random()?;
        let mut shared = vec![
            us.keys.agree(&signed)?,
            base.agree(&theirs)?,
            base.agree(&signed)?,
        ];
        if let Some(once) = &once {
            shared.push(base.agree(once)?);
        }
        let ours = KeyPair::random()?;
        let mut state = State {
            theirs,
            base: base.public,
            root: first_root(&shared)?,
            ours: Pair::of(&ours),
            turned_to: signed,
            previous: 0,
            sending: None,
            receiving: Vec::new(),
            pending: Some(Pending {
                signed: them.signed.0,
                once: them.once.map(|(id, _)| id),
            }),
        };
        state.sending = Some(state.turn(&signed)?);
        Ok(Self {
            registration: them.registration,
            now: state,
            old: Vec::new(),
        })
    }

    /// Begins one from the first message of the other side, and opens it. With `known`, that one stays in case something
    /// of it is still on its way.
    pub fn answer(
        known: Option<Self>,
        us: &Identity,
        keys: &impl PreKeys,
        first: &[u8],
    ) -> Result<(Self, Opened), CryptoError> {
        let first = First::read(first)?;
        // It comes with every message until they have heard from us.
        if let Some(mut session) = known.clone()
            && session.states().any(|state| state.base == first.base)
        {
            let plain = session.open(us, first.message)?;
            return Ok((session, Opened { plain, used: None }));
        }
        let signed = keys.signed(first.signed).ok_or(CryptoError::MissingKey)?;
        let once = first
            .once
            .map(|id| keys.once(id).ok_or(CryptoError::MissingKey));
        let once = once.transpose()?;
        let mut shared = vec![
            signed.agree(&first.identity)?,
            us.keys.agree(&first.base)?,
            signed.agree(&first.base)?,
        ];
        if let Some(once) = &once {
            shared.push(once.agree(&first.base)?);
        }
        let mut state = State {
            theirs: first.identity,
            base: first.base,
            root: first_root(&shared)?,
            ours: Pair::of(&signed),
            turned_to: signed.public,
            previous: 0,
            sending: None,
            receiving: Vec::new(),
            pending: None,
        };
        let plain = state.open(us, first.message)?;
        let old = known.map_or_else(Vec::new, |known| {
            let mut old = known.old;
            old.insert(0, known.now);
            old.truncate(MOST_OLD);
            old
        });
        let session = Self {
            registration: first.registration,
            now: state,
            old,
        };
        let used = first.once;
        Ok((session, Opened { plain, used }))
    }

    /// Keeps what was there before a new one was begun by us.
    #[must_use]
    pub fn after(mut self, known: Self) -> Self {
        self.old = known.old;
        self.old.insert(0, known.now);
        self.old.truncate(MOST_OLD);
        self
    }

    fn states(&self) -> impl Iterator<Item = &State> {
        std::iter::once(&self.now).chain(&self.old)
    }

    /// Of the other side.
    pub fn registration(&self) -> u32 {
        self.registration
    }

    /// Whom it is with. If this changes, it is another device or somebody else.
    pub fn identity(&self) -> [u8; 33] {
        marked(&self.now.theirs)
    }

    pub fn seal(&mut self, us: &Identity, plain: &[u8]) -> Result<Sealed, CryptoError> {
        let state = &mut self.now;
        let chain = state.sending.as_mut().ok_or(CryptoError::MissingKey)?;
        let (place, key) = chain.step()?;
        let keys = MessageKeys::from(&key)?;
        let inside = [
            bytes(1, &marked(&state.ours.public)),
            number(2, place.into()),
            number(3, state.previous.into()),
            bytes(4, &keys.seal(plain)),
        ];
        let mut message = vec![VERSION];
        message.extend(inside.concat());
        let proof = keys.prove(&us.keys.public(), &marked(&state.theirs), &message);
        message.extend(proof);
        let Some(pending) = &state.pending else {
            return Ok(Sealed {
                kind: Kind::Usual,
                bytes: message,
            });
        };
        let once = pending.once.map(|id| number(1, id.into()));
        let whole = [
            vec![VERSION],
            number(5, us.registration.into()),
            once.unwrap_or_default(),
            number(6, pending.signed.into()),
            bytes(2, &marked(&state.base)),
            bytes(3, &us.keys.public()),
            bytes(4, &message),
        ];
        Ok(Sealed {
            kind: Kind::First,
            bytes: whole.concat(),
        })
    }

    /// Opens a usual message. Nothing changes if it cannot be opened.
    pub fn open(
        &mut self,
        us: &Identity,
        message: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        let mut state = self.now.clone();
        let failed = match state.open(us, message) {
            Ok(plain) => {
                self.now = state;
                return Ok(plain);
            }
            Err(failed) => failed,
        };
        for place in 0..self.old.len() {
            let mut state = self.old[place].clone();
            if let Ok(plain) = state.open(us, message) {
                // The other side still uses this one, so it is what we answer with.
                self.old.remove(place);
                self.old.insert(0, std::mem::replace(&mut self.now, state));
                return Ok(plain);
            }
        }
        Err(failed)
    }

    /// For the database, where it has to be encrypted.
    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        Zeroizing::new(serde_json::to_vec(self).expect("only numbers"))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        serde_json::from_slice(bytes).map_err(|_| CryptoError::Malformed)
    }
}

impl State {
    /// Mixes an agreement with that key into the root, which gives the next chain.
    fn turn(&mut self, to: &Key) -> Result<Chain, CryptoError> {
        let shared = self.ours.keys().agree(to)?;
        let mut both = Zeroizing::new([0; 64]);
        derive(&self.root, &*shared, TURN, &mut *both)?;
        let (mut root, mut chain) = ([0; 32], [0; 32]);
        root.copy_from_slice(&both[..32]);
        chain.copy_from_slice(&both[32..]);
        self.root = root;
        Ok(Chain::new(chain))
    }

    fn open(&mut self, us: &Identity, message: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        let usual = Usual::read(message)?;
        if !self.receiving.iter().any(|(of, _)| *of == usual.turn) {
            self.follow(&usual)?;
        }
        let chain = self
            .receiving
            .iter_mut()
            .find(|(of, _)| *of == usual.turn)
            .map(|(_, chain)| chain)
            .ok_or(CryptoError::Malformed)?;
        let keys = MessageKeys::from(&chain.take(usual.place)?)?;
        let proof = keys.prove(&marked(&self.theirs), &us.keys.public(), usual.proven);
        if !is_same(&proof, usual.proof) {
            return Err(CryptoError::Malformed);
        }
        let plain = keys.open(usual.sealed)?;
        // They have the session now.
        self.pending = None;
        Ok(plain)
    }

    /// The other side has a new key, and so do we then.
    fn follow(&mut self, usual: &Usual) -> Result<(), CryptoError> {
        let last = self.turned_to;
        if let Some((_, chain)) = self.receiving.iter_mut().find(|(of, _)| *of == last) {
            // `previous` is the number of the last one in the chain before.
            chain.skip_to(usual.previous.saturating_add(1))?;
            chain.key = None;
        }
        let chain = self.turn(&usual.turn)?;
        self.receiving.push((usual.turn, chain));
        let over = self.receiving.len().saturating_sub(MOST_CHAINS);
        self.receiving.drain(..over);
        self.previous = self
            .sending
            .as_ref()
            .map_or(0, |chain| chain.next.saturating_sub(1));
        self.ours = Pair::of(&KeyPair::random()?);
        self.turned_to = usual.turn;
        self.sending = Some(self.turn(&usual.turn)?);
        Ok(())
    }
}

/// What a message is sealed with.
struct MessageKeys(Zeroizing<[u8; 96]>);

impl MessageKeys {
    fn from(seed: &Key) -> Result<Self, CryptoError> {
        let mut keys = Zeroizing::new([0; 96]);
        derive(&[0; 32], seed, MESSAGE, &mut *keys)?;
        Ok(Self(keys))
    }

    fn seal(&self, plain: &[u8]) -> Vec<u8> {
        cbc::Encryptor::<Aes256>::new_from_slices(&self.0[..32], &self.0[64..80])
            .expect("the right sizes")
            .encrypt_padded_vec_mut::<Pkcs7>(plain)
    }

    fn open(&self, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        cbc::Decryptor::<Aes256>::new_from_slices(&self.0[..32], &self.0[64..80])
            .expect("the right sizes")
            .decrypt_padded_vec_mut::<Pkcs7>(sealed)
            .map(Zeroizing::new)
            .map_err(|_| CryptoError::Malformed)
    }

    /// Of who has sealed it, and for whom.
    fn prove(&self, from: &[u8; 33], to: &[u8; 33], message: &[u8]) -> [u8; PROOF] {
        let whole = mac(&self.0[32..64], &[&from[..], to, message].concat());
        let mut proof = [0; PROOF];
        proof.copy_from_slice(&whole[..PROOF]);
        proof
    }
}

struct Usual<'a> {
    turn: Key,
    place: u32,
    previous: u32,
    sealed: &'a [u8],
    proven: &'a [u8],
    proof: &'a [u8],
}

impl<'a> Usual<'a> {
    fn read(message: &'a [u8]) -> Result<Self, CryptoError> {
        let end = message
            .len()
            .checked_sub(PROOF)
            .ok_or(CryptoError::Malformed)?;
        let (proven, proof) = message.split_at(end);
        let (mut turn, mut place, mut previous, mut sealed) = (None, 0, 0, None);
        for field in fields(inside(proven)?) {
            match field? {
                (1, Field::Bytes(key)) => turn = Some(read_public(key)?),
                (2, Field::Number(number)) => place = small(number)?,
                (3, Field::Number(number)) => previous = small(number)?,
                (4, Field::Bytes(bytes)) => sealed = Some(bytes),
                _ => {}
            }
        }
        Ok(Self {
            turn: turn.ok_or(CryptoError::Malformed)?,
            place,
            previous,
            sealed: sealed.ok_or(CryptoError::Malformed)?,
            proven,
            proof,
        })
    }
}

struct First<'a> {
    registration: u32,
    once: Option<u32>,
    signed: u32,
    base: Key,
    identity: Key,
    message: &'a [u8],
}

impl<'a> First<'a> {
    fn read(message: &'a [u8]) -> Result<Self, CryptoError> {
        let (mut registration, mut once, mut signed) = (0, None, None);
        let (mut base, mut identity, mut within) = (None, None, None);
        for field in fields(inside(message)?) {
            match field? {
                (1, Field::Number(number)) => once = Some(small(number)?),
                (2, Field::Bytes(key)) => base = Some(read_public(key)?),
                (3, Field::Bytes(key)) => identity = Some(read_public(key)?),
                (4, Field::Bytes(bytes)) => within = Some(bytes),
                (5, Field::Number(number)) => registration = small(number)?,
                (6, Field::Number(number)) => signed = Some(small(number)?),
                _ => {}
            }
        }
        let missing = CryptoError::Malformed;
        Ok(Self {
            registration,
            once,
            signed: signed.ok_or(missing)?,
            base: base.ok_or(missing)?,
            identity: identity.ok_or(missing)?,
            message: within.ok_or(missing)?,
        })
    }
}

/// Whom the first message is from, before it is opened.
pub fn sender_of(first: &[u8]) -> Result<[u8; 33], CryptoError> {
    First::read(first).map(|first| marked(&first.identity))
}

/// Signs a key that lies at the server.
pub fn sign_pre_key(us: &Identity, key: &PreKey) -> Result<[u8; 64], CryptoError> {
    sign(&us.keys, &key.keys.public())
}

/// What stands after the version.
fn inside(message: &[u8]) -> Result<&[u8], CryptoError> {
    let (version, rest) = message.split_first().ok_or(CryptoError::Malformed)?;
    if version >> 4 != 3 || version & 15 > 3 {
        return Err(CryptoError::UnknownScheme(*version));
    }
    Ok(rest)
}

fn small(number: u64) -> Result<u32, CryptoError> {
    u32::try_from(number).map_err(|_| CryptoError::Malformed)
}

fn marked(key: &Key) -> [u8; 33] {
    let mut whole = [KIND; 33];
    whole[1..].copy_from_slice(key);
    whole
}

fn first_root(shared: &[Zeroizing<Key>]) -> Result<Key, CryptoError> {
    let mut secret = Zeroizing::new(vec![0xff; 32]);
    for part in shared {
        secret.extend_from_slice(&**part);
    }
    let mut root = [0; 32];
    derive(&[0; 32], &secret, FIRST, &mut root)?;
    Ok(root)
}

fn derive(salt: &Key, secret: &[u8], purpose: &[u8], out: &mut [u8]) -> Result<(), CryptoError> {
    Hkdf::<Sha256>::new(Some(salt), secret)
        .expand(purpose, out)
        .map_err(|_| CryptoError::Malformed)
}

/// HMAC with SHA-256, which is the first half of HKDF.
fn mac(key: &[u8], message: &[u8]) -> Zeroizing<Key> {
    Zeroizing::new(Hkdf::<Sha256>::extract(Some(key), message).0.into())
}

/// Takes as long for every difference.
fn is_same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

#[cfg(test)]
mod tests {
    use base64::{Engine, engine::general_purpose::STANDARD as BASE64};

    use super::*;

    struct Device {
        us: Identity,
        signed: PreKey,
        once: Vec<PreKey>,
    }

    impl PreKeys for Device {
        fn signed(&self, id: u32) -> Option<KeyPair> {
            (id == self.signed.id).then(|| self.signed.keys.again())
        }

        fn once(&self, id: u32) -> Option<KeyPair> {
            let key = self.once.iter().find(|key| key.id == id)?;
            Some(key.keys.again())
        }
    }

    fn device(registration: u32) -> Device {
        let key = |id| PreKey {
            id,
            keys: KeyPair::random().unwrap(),
        };
        Device {
            us: Identity {
                keys: KeyPair::random().unwrap(),
                registration,
            },
            signed: key(registration + 1),
            once: vec![key(registration + 2), key(registration + 3)],
        }
    }

    fn bundle(of: &Device, once: Option<usize>) -> Bundle {
        Bundle {
            registration: of.us.registration,
            identity: of.us.keys.public(),
            signed: (of.signed.id, of.signed.keys.public()),
            signature: sign_pre_key(&of.us, &of.signed).unwrap(),
            once: once.map(|n| (of.once[n].id, of.once[n].keys.public())),
        }
    }

    /// Two that have talked, and what was said.
    fn acquainted() -> (Device, Session, Device, Session) {
        let (anh, ba) = (device(10), device(20));
        let mut of_anh = Session::begin(&anh.us, &bundle(&ba, Some(0))).unwrap();
        let first = of_anh.seal(&anh.us, b"chao").unwrap();
        assert_eq!((first.kind, first.number()), (Kind::First, 3));
        let (of_ba, opened) = Session::answer(None, &ba.us, &ba, &first.bytes).unwrap();
        assert_eq!((&**opened.plain, opened.used), (&b"chao"[..], Some(22)));
        (anh, of_anh, ba, of_ba)
    }

    /// Made by the library that the official client for computers uses, for the same made-up keys.
    #[test]
    fn what_the_official_library_seals_can_be_opened() {
        let key = |id, secret| PreKey {
            id,
            keys: KeyPair::from_secret([secret; 32]),
        };
        let device = Device {
            us: Identity {
                keys: KeyPair::from_secret([1; 32]),
                registration: 77,
            },
            signed: key(78, 2),
            once: vec![key(79, 3)],
        };
        let read = |text: &str| BASE64.decode(text).unwrap();
        let first = read(concat!(
            "Myi+RQhPME4SIQVR7NC13UVzim4tEpEMgBco5WoKJrgYcYKh/srbpnN+ERohBTxclwKUg5cC1BQ6eIX2caXhP3aO",
            "wChw9O9cFxWS/RRoIkIzCiEFoztuStDAlpmIFbKQfXedTP2L/prdMq7Q2pDELHyd/gwQABgAIhBErQIU+Hf58vOr",
            "bINBfoPOJpxJjJZUhWI=",
        ));
        let second = read(concat!(
            "Myi+RQhPME4SIQVR7NC13UVzim4tEpEMgBco5WoKJrgYcYKh/srbpnN+ERohBTxclwKUg5cC1BQ6eIX2caXhP3aO",
            "wChw9O9cFxWS/RRoIkIzCiEFoztuStDAlpmIFbKQfXedTP2L/prdMq7Q2pDELHyd/gwQARgAIhDHZ/V+vhTIz2uh",
            "WWu/hnDksovRZmgudEg=",
        ));
        // They come in the wrong order.
        let (session, opened) = Session::answer(None, &device.us, &device, &second).unwrap();
        assert_eq!((&**opened.plain, opened.used), ("hai".as_bytes(), Some(79)));
        let (_, opened) = Session::answer(Some(session), &device.us, &device, &first).unwrap();
        assert_eq!((&**opened.plain, opened.used), ("một".as_bytes(), None));
    }

    #[test]
    fn both_sides_talk_and_every_message_looks_different() {
        for once in [Some(1), None] {
            let (anh, ba) = (device(10), device(20));
            let mut of_anh = Session::begin(&anh.us, &bundle(&ba, once)).unwrap();
            let first = of_anh.seal(&anh.us, b"1").unwrap();
            assert_eq!(sender_of(&first.bytes).unwrap(), anh.us.keys.public());
            let (mut of_ba, opened) = Session::answer(None, &ba.us, &ba, &first.bytes).unwrap();
            assert_eq!(opened.used.is_some(), once.is_some());
            assert_eq!((of_ba.registration(), of_anh.registration()), (10, 20));
            for turn in 0..6_u8 {
                let back = of_ba.seal(&ba.us, &[turn; 40]).unwrap();
                assert_eq!(back.kind, Kind::Usual);
                assert_eq!(**of_anh.open(&anh.us, &back.bytes).unwrap(), [turn; 40]);
                let one = of_anh.seal(&anh.us, b"").unwrap();
                let two = of_anh.seal(&anh.us, b"").unwrap();
                assert_eq!(one.kind, Kind::Usual, "they have answered");
                assert_ne!(one, two);
                assert!(of_ba.open(&ba.us, &one.bytes).unwrap().is_empty());
                assert!(of_ba.open(&ba.us, &two.bytes).unwrap().is_empty());
            }
        }
    }

    #[test]
    fn what_comes_late_or_in_disorder_is_opened_but_only_once() {
        let (anh, mut of_anh, ba, mut of_ba) = acquainted();
        let say = |session: &mut Session, text: &str| {
            session.seal(&anh.us, text.as_bytes()).unwrap().bytes
        };
        // Until there is an answer, each of them could be the first.
        let early: Vec<_> = ["a", "b", "c"]
            .iter()
            .map(|text| say(&mut of_anh, text))
            .collect();
        let (again, opened) = Session::answer(Some(of_ba), &ba.us, &ba, &early[2]).unwrap();
        of_ba = again;
        assert_eq!((&**opened.plain, opened.used), (&b"c"[..], None));
        let back = of_ba.seal(&ba.us, b"?").unwrap();
        of_anh.open(&anh.us, &back.bytes).unwrap();
        let late: Vec<_> = ["d", "e"]
            .iter()
            .map(|text| say(&mut of_anh, text))
            .collect();
        assert_eq!(**of_ba.open(&ba.us, &late[1]).unwrap(), b"e"[..]);
        // Of the chain before.
        let (again, opened) = Session::answer(Some(of_ba), &ba.us, &ba, &early[0]).unwrap();
        of_ba = again;
        assert_eq!(&**opened.plain, b"a");
        assert_eq!(**of_ba.open(&ba.us, &late[0]).unwrap(), b"d"[..]);
        assert!(of_ba.open(&ba.us, &late[0]).is_err(), "a second time");
    }

    #[test]
    fn it_goes_on_after_it_was_kept() {
        let (anh, of_anh, ba, of_ba) = acquainted();
        let mut of_ba = Session::from_bytes(&of_ba.to_bytes()).unwrap();
        let mut of_anh = Session::from_bytes(&of_anh.to_bytes()).unwrap();
        let back = of_ba.seal(&ba.us, "ừ".as_bytes()).unwrap();
        let plain = of_anh.open(&anh.us, &back.bytes).unwrap();
        assert_eq!(**plain, *"ừ".as_bytes());
        assert!(Session::from_bytes(b"{}").is_err());
    }

    #[test]
    fn whatever_was_changed_is_refused_and_changes_nothing() {
        let (anh, mut of_anh, ba, mut of_ba) = acquainted();
        let back = of_ba.seal(&ba.us, b"that is it").unwrap().bytes;
        let before = of_anh.to_bytes();
        for place in 0..back.len() {
            let mut changed = back.clone();
            changed[place] ^= 1;
            assert!(of_anh.open(&anh.us, &changed).is_err(), "byte {place}");
        }
        for length in 0..back.len() {
            assert!(of_anh.open(&anh.us, &back[..length]).is_err());
        }
        assert_eq!(before, of_anh.to_bytes());
        // Somebody else has the same message.
        assert!(of_anh.open(&ba.us, &back).is_err());
        assert_eq!(**of_anh.open(&anh.us, &back).unwrap(), b"that is it"[..]);

        let mut forged = bundle(&ba, None);
        forged.signature[3] ^= 1;
        assert!(Session::begin(&anh.us, &forged).is_err());
        let mut other = bundle(&ba, None);
        other.signed.1 = device(1).signed.keys.public();
        assert!(Session::begin(&anh.us, &other).is_err());
    }

    #[test]
    fn a_new_session_leaves_the_old_one_for_what_is_on_its_way() {
        let (anh, mut of_anh, ba, mut of_ba) = acquainted();
        let on_its_way = of_ba.seal(&ba.us, b"old").unwrap();
        let fresh = Session::begin(&anh.us, &bundle(&ba, Some(1))).unwrap();
        of_anh = fresh.after(of_anh);
        let first = of_anh.seal(&anh.us, b"new").unwrap();
        assert_eq!(
            **of_anh.open(&anh.us, &on_its_way.bytes).unwrap(),
            b"old"[..]
        );
        let (mut of_ba, opened) = Session::answer(Some(of_ba), &ba.us, &ba, &first.bytes).unwrap();
        assert_eq!(&**opened.plain, b"new");
        let back = of_ba.seal(&ba.us, b"ok").unwrap();
        assert_eq!(**of_anh.open(&anh.us, &back.bytes).unwrap(), b"ok"[..]);
    }

    #[test]
    fn nobody_can_make_us_count_for_ever() {
        let (anh, mut of_anh, ba, mut of_ba) = acquainted();
        let back = of_ba.seal(&ba.us, b"").unwrap();
        of_anh.open(&anh.us, &back.bytes).unwrap();
        for _ in 0..=MOST_MISSING {
            of_ba.seal(&ba.us, b"").unwrap();
        }
        let far = of_ba.seal(&ba.us, b"").unwrap();
        assert_eq!(of_anh.open(&anh.us, &far.bytes), Err(CryptoError::TooLarge));
    }
}
