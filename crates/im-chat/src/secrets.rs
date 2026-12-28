//! Keeps the keys of this computer for end-to-end encrypted conversations, and opens and seals with them.
//!
//! Every step of a session is stored before anybody sees what came of it, so that no key is ever used twice and nothing
//! that was opened gets lost.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;
use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use im_crypto::KeyPair;
use im_crypto::signal::{Identity, Kind, Opened, PreKey, PreKeys, Session, sign_pre_key};
use im_model::{ConversationKind, END_TO_END, ErrorCode};
use im_store::{IncomingMessage, SecretKey, SecretStep, Store};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256, Sha512};
use tokio::sync::{Mutex, MutexGuard};
use zeroize::Zeroizing;

use crate::encrypted::{
    ACKNOWLEDGE, ASK_KEYS, BEGIN, Begun, COMPUTER, ForDevice, MORE_KEYS, PROCESSED, SUBMIT_KEYS,
    acknowledge, begin, more_keys, new_keys, our_devices, processed, read_begun, read_bundles,
    read_sealed, unwrap, whose_keys, wrap,
};
use crate::parse::number;
use crate::realtime::Outbox;

/// What is kept of ourselves in the store, under this name.
const IDENTITY: &str = "secret identity";
/// Who is known by which keys, under this name.
const MET: &str = "secret people";
/// A device that joins so soon after the first one belongs to the beginning.
const TOGETHER_MS: i64 = 10 * 60 * 1000;
const PATIENCE: Duration = Duration::from_secs(20);
/// One-time keys at the service, and when there have to be more.
const ONCE: u32 = 20;
const FEW: usize = 8;
/// Of registrations, as Signal has it.
const LARGEST: u32 = 0x3fff;

/// The encrypted conversations of one account. Cheap to copy.
#[derive(Clone)]
pub struct Secrets(Arc<Inner>);

struct Inner {
    store: Store,
    outbox: Outbox,
    own: String,
    /// Only one step at a time. Never held while waiting for the service, whose answer comes on the way that events
    /// come on, and those need this as well.
    stepping: Mutex<()>,
}

struct Ourselves {
    us: Identity,
    signed: u32,
    /// The service has our keys.
    is_known: bool,
}

/// The devices of one person, as we have met them.
#[derive(Default, Serialize, Deserialize)]
struct Met {
    /// What each is known by, in base64.
    devices: BTreeMap<u32, String>,
    since_ms: i64,
    /// That is not what it was, and nobody has said yet that it is fine.
    doubted: bool,
}

impl Met {
    /// Tells whether anything is new.
    fn meet(&mut self, device: u32, key: &[u8; 33], now_ms: i64) -> bool {
        let key = BASE64.encode(key);
        let before = self.devices.insert(device, key.clone());
        if before.as_ref() == Some(&key) {
            return false;
        }
        if self.since_ms == 0 {
            self.since_ms = now_ms;
        }
        self.doubted |= before.is_some() || now_ms - self.since_ms > TOGETHER_MS;
        true
    }
}

/// Thirty digits for the keys of all devices of one person. As with Signal, making it takes long enough that nobody finds
/// other keys with the same digits.
fn digits_of(keys: &BTreeSet<Vec<u8>>) -> String {
    const ROUNDS: usize = 5200;
    let keys: Vec<u8> = keys.iter().flatten().copied().collect();
    let mut sum = keys.clone();
    for _ in 0..ROUNDS {
        sum = Sha512::new()
            .chain_update(&sum)
            .chain_update(&keys)
            .finalize()
            .to_vec();
    }
    let groups = sum.chunks(5).take(6).map(|bytes| {
        let number = bytes
            .iter()
            .fold(0_u64, |all, byte| all << 8 | u64::from(*byte));
        format!("{:05}", number % 100_000)
    });
    groups.collect()
}

/// All keys that lie at the service.
struct Keys(Vec<SecretKey>);

impl Keys {
    fn find(&self, id: u32, once: bool) -> Option<KeyPair> {
        let key = self.0.iter().find(|key| key.id == id && key.once == once)?;
        Some(KeyPair::from_secret(*key.secret))
    }
}

impl PreKeys for Keys {
    fn signed(&self, id: u32) -> Option<KeyPair> {
        self.find(id, false)
    }

    fn once(&self, id: u32) -> Option<KeyPair> {
        self.find(id, true)
    }
}

fn now_ms() -> i64 {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    i64::try_from(now.as_millis()).unwrap_or(i64::MAX)
}

fn internal<E>(_: E) -> ErrorCode {
    ErrorCode::Internal
}

fn fresh_keys(ids: impl Iterator<Item = u32>) -> Result<Vec<PreKey>, ErrorCode> {
    let fresh = ids.map(|id| {
        let keys = KeyPair::random().map_err(internal)?;
        Ok(PreKey { id, keys })
    });
    fresh.collect()
}

fn to_keep(key: &PreKey, once: bool) -> SecretKey {
    SecretKey {
        id: key.id,
        once,
        secret: Zeroizing::new(*key.keys.secret()),
    }
}

/// Says nothing about the content.
fn name_of(text: &str) -> Vec<u8> {
    Sha256::digest(text).to_vec()
}

impl Secrets {
    pub fn new(store: Store, outbox: Outbox, own: &str) -> Self {
        Self(Arc::new(Inner {
            store,
            outbox,
            own: own.to_owned(),
            stepping: Mutex::default(),
        }))
    }

    async fn stepping(&self) -> MutexGuard<'_, ()> {
        self.0.stepping.lock().await
    }

    async fn ourselves(&self) -> Result<Option<Ourselves>, ErrorCode> {
        let Some(kept) = self.0.store.kept(IDENTITY).await.map_err(internal)? else {
            return Ok(None);
        };
        let kept: Value = serde_json::from_str(&kept).map_err(internal)?;
        let small = |name: &str| number(&kept[name]).and_then(|n| u32::try_from(n).ok());
        let secret = BASE64.decode(kept["secret"].as_str().unwrap_or_default());
        let secret: [u8; 32] = secret.map_err(internal)?.try_into().map_err(internal)?;
        Ok(Some(Ourselves {
            us: Identity {
                keys: KeyPair::from_secret(secret),
                registration: small("registration").ok_or(ErrorCode::Internal)?,
            },
            signed: small("signed").ok_or(ErrorCode::Internal)?,
            is_known: kept["known"] == true,
        }))
    }

    async fn keep(&self, ourselves: &Ourselves) -> Result<(), ErrorCode> {
        let kept = Zeroizing::new(
            json!({
                "secret": BASE64.encode(ourselves.us.keys.secret()), "registration": ourselves.us.registration,
                "signed": ourselves.signed, "known": ourselves.is_known,
            })
            .to_string(),
        );
        self.0.store.keep(IDENTITY, &kept).await.map_err(internal)
    }

    /// Whether others can write to this computer in secret.
    pub async fn are_known(&self) -> bool {
        matches!(self.ourselves().await, Ok(Some(ourselves)) if ourselves.is_known)
    }

    /// Gives the service keys of this computer, if it has none. From then on whoever writes to us in secret seals for
    /// this computer as well.
    pub async fn become_known(&self) -> Result<(), ErrorCode> {
        let (mut ourselves, given) = {
            let _step = self.stepping().await;
            if let Some(ourselves) = self.ourselves().await?.filter(|one| one.is_known) {
                drop(ourselves);
                return Ok(());
            }
            let registration = getrandom::u32().map_err(internal)? % LARGEST + 1;
            let us = Identity {
                keys: KeyPair::random().map_err(internal)?,
                registration,
            };
            let signed = fresh_keys(std::iter::once(registration + 1))?.remove(0);
            let once = fresh_keys(registration + 2..registration + 2 + ONCE)?;
            let signature = sign_pre_key(&us, &signed).map_err(internal)?;
            let given = new_keys(&us, &signed, &signature, &once);
            let mut kept: Vec<_> = once.iter().map(|key| to_keep(key, true)).collect();
            kept.push(to_keep(&signed, false));
            self.0.store.begin_secrets(kept).await.map_err(internal)?;
            let ourselves = Ourselves {
                us,
                signed: signed.id,
                is_known: false,
            };
            self.keep(&ourselves).await?;
            (ourselves, given)
        };
        self.0
            .outbox
            .ask(SUBMIT_KEYS, Some(given), PATIENCE)
            .await?;
        ourselves.is_known = true;
        self.keep(&ourselves).await?;
        log::info!("this computer has keys for encrypted conversations");
        Ok(())
    }

    async fn met(&self) -> BTreeMap<String, Met> {
        let kept = self.0.store.kept(MET).await.ok().flatten();
        kept.and_then(|kept| serde_json::from_str(&kept).ok())
            .unwrap_or_default()
    }

    async fn keep_met(&self, met: &BTreeMap<String, Met>) -> Result<(), ErrorCode> {
        let kept = serde_json::to_string(met).map_err(internal)?;
        self.0.store.keep(MET, &kept).await.map_err(internal)
    }

    /// To be called within a step.
    async fn meet(&self, person: &str, devices: &[(u32, [u8; 33])]) -> Result<(), ErrorCode> {
        let mut all = self.met().await;
        let one = all.entry(person.to_owned()).or_default();
        let now = now_ms();
        let news = devices
            .iter()
            .filter(|(device, key)| one.meet(*device, key, now))
            .count();
        if one.doubted && news > 0 {
            log::warn!("the keys of somebody are not what they were");
        }
        if news > 0 {
            self.keep_met(&all).await?;
        }
        Ok(())
    }

    /// The ids of those whose keys are not what they were.
    pub async fn doubted(&self) -> HashSet<String> {
        let met = self.met().await;
        let doubted = met.into_iter().filter(|(_, one)| one.doubted);
        doubted.map(|(person, _)| person).collect()
    }

    /// It is fine that these keys are others now.
    pub async fn trust(&self, person: &str) -> Result<(), ErrorCode> {
        let _step = self.stepping().await;
        let mut all = self.met().await;
        if let Some(one) = all.get_mut(person) {
            one.doubted = false;
            self.keep_met(&all).await?;
        }
        Ok(())
    }

    /// Sixty digits for the keys of both sides. If the other person sees the same ones, nobody is between the two.
    pub async fn code_with(&self, person: &str) -> Result<String, ErrorCode> {
        let _step = self.stepping().await;
        let ourselves = self.ourselves().await?.ok_or(ErrorCode::NotFound)?;
        let mut sides = Vec::new();
        for whom in [&*self.0.own, person] {
            let mut keys = BTreeSet::new();
            let devices = self.0.store.secret_devices(whom).await.map_err(internal)?;
            for device in devices {
                if let Some(session) = self.session(whom, device).await? {
                    keys.insert(session.identity().to_vec());
                }
            }
            if whom == self.0.own {
                keys.insert(ourselves.us.keys.public().to_vec());
            }
            if keys.is_empty() {
                return Err(ErrorCode::NotFound);
            }
            sides.push(keys);
        }
        let digits = tokio::task::spawn_blocking(move || {
            let mut digits: Vec<_> = sides.iter().map(digits_of).collect();
            digits.sort();
            digits.concat()
        });
        digits.await.map_err(internal)
    }

    /// Whether what we write to this person is sealed.
    pub async fn are_with(&self, person: &str) -> bool {
        let devices = self.0.store.secret_devices(person).await;
        devices.is_ok_and(|devices| !devices.is_empty())
    }

    /// Begins sessions with all devices of a person, and with our own others, which get a copy. `Unavailable` means that
    /// the person has none that can do it.
    pub async fn begin_with(&self, person: &str) -> Result<(), ErrorCode> {
        self.become_known().await?;
        for whom in [person, &*self.0.own] {
            let is_own = whom == self.0.own;
            let asked = whose_keys(whom);
            let answer = self.0.outbox.ask(ASK_KEYS, Some(asked), PATIENCE).await;
            let mut bundles = match answer {
                Ok(answer) => read_bundles(&answer, whom),
                // Having no other device is no obstacle.
                Err(ErrorCode::Rejected) if is_own => Vec::new(),
                Err(ErrorCode::Rejected) => return Err(ErrorCode::Unavailable),
                Err(error) => return Err(error),
            };
            if is_own {
                bundles.retain(|(device, _)| *device != COMPUTER);
            }
            if bundles.is_empty() {
                if is_own {
                    continue;
                }
                return Err(ErrorCode::Unavailable);
            }
            let sealed = {
                let _step = self.stepping().await;
                let ourselves = self.ourselves().await?.ok_or(ErrorCode::Internal)?;
                let hello = our_devices(&self.others().await?);
                let (mut sealed, mut steps) = (Vec::new(), Vec::new());
                for (device, bundle) in &bundles {
                    let mut session = Session::begin(&ourselves.us, bundle).map_err(|_| {
                        log::warn!("the keys of device {device} are not good");
                        ErrorCode::Unavailable
                    })?;
                    if let Some(known) = self.session(whom, *device).await? {
                        session = session.after(known);
                    }
                    let first = session.seal(&ourselves.us, hello.as_bytes());
                    sealed.push((*device, wrap(&first.map_err(internal)?)));
                    steps.push(SecretStep {
                        person: whom.to_owned(),
                        device: *device,
                        session: session.to_bytes(),
                        ..SecretStep::default()
                    });
                }
                self.0.store.step_secrets(steps).await.map_err(internal)?;
                let devices: Vec<_> = bundles
                    .iter()
                    .map(|(device, bundle)| (*device, bundle.identity))
                    .collect();
                self.meet(whom, &devices).await?;
                sealed
            };
            let told = begin(whom, &sealed);
            self.0.outbox.ask(BEGIN, Some(told), PATIENCE).await?;
        }
        Ok(())
    }

    /// Our own devices beside this computer, as far as there are sessions with them.
    async fn others(&self) -> Result<Vec<u32>, ErrorCode> {
        let devices = self.0.store.secret_devices(&self.0.own).await;
        devices.map_err(internal)
    }

    async fn session(&self, person: &str, device: u32) -> Result<Option<Session>, ErrorCode> {
        let kept = self.0.store.secret_session(person, device).await;
        let kept = kept.map_err(internal)?;
        kept.map(|kept| Session::from_bytes(&kept).map_err(internal))
            .transpose()
    }

    /// Seals words for every device that is to read them. They may be sent after this, and have to be sealed again for a
    /// second try.
    pub async fn seal(&self, person: &str, words: &[String]) -> Result<Vec<ForDevice>, ErrorCode> {
        let _step = self.stepping().await;
        let ourselves = self.ourselves().await?.ok_or(ErrorCode::Unavailable)?;
        let (mut sealed, mut steps) = (Vec::new(), Vec::new());
        let own = &*self.0.own;
        for whom in [person, own] {
            // In our own notes both are the same.
            if whom == own && person == own && !sealed.is_empty() {
                break;
            }
            let devices = self.0.store.secret_devices(whom).await.map_err(internal)?;
            for device in devices {
                let Some(mut session) = self.session(whom, device).await? else {
                    continue;
                };
                let mut texts = Vec::new();
                for word in words {
                    texts.push(match word.as_bytes() {
                        [] => String::new(),
                        word => wrap(&session.seal(&ourselves.us, word).map_err(internal)?),
                    });
                }
                sealed.push(ForDevice {
                    person: whom.to_owned(),
                    device,
                    registration: session.registration(),
                    texts,
                });
                steps.push(SecretStep {
                    person: whom.to_owned(),
                    device,
                    session: session.to_bytes(),
                    ..SecretStep::default()
                });
            }
        }
        if !sealed.iter().any(|one| one.person == person) {
            return Err(ErrorCode::Unavailable);
        }
        self.0.store.step_secrets(steps).await.map_err(internal)?;
        Ok(sealed)
    }

    /// Which number tells the other side what we were when the session began.
    pub async fn registration(&self) -> u32 {
        let ourselves = self.ourselves().await.ok().flatten();
        ourselves.map_or(0, |ourselves| ourselves.us.registration)
    }

    /// Opens what one device has sealed for this computer. The same text can be opened again for a while.
    pub async fn open(&self, person: &str, device: u32, text: &str) -> Result<String, ErrorCode> {
        let _step = self.stepping().await;
        let name = name_of(text);
        let before = self.0.store.secret_opened(name.clone()).await;
        let plain = if let Some(plain) = before.map_err(internal)? {
            plain
        } else {
            self.open_first(person, device, text, name).await?
        };
        String::from_utf8(plain.to_vec()).map_err(internal)
    }

    async fn open_first(
        &self,
        person: &str,
        device: u32,
        text: &str,
        name: Vec<u8>,
    ) -> Result<Zeroizing<Vec<u8>>, ErrorCode> {
        let sealed = unwrap(text).ok_or(ErrorCode::Rejected)?;
        let ourselves = self.ourselves().await?.ok_or(ErrorCode::Unavailable)?;
        let known = self.session(person, device).await?;
        let refused = |error| {
            log::warn!("a sealed message of device {device} cannot be opened: {error}");
            ErrorCode::Rejected
        };
        let (session, opened) = match sealed.kind {
            Kind::First => {
                let keys = Keys(self.0.store.secret_keys().await.map_err(internal)?);
                let answer = Session::answer(known, &ourselves.us, &keys, &sealed.bytes);
                answer.map_err(refused)?
            }
            Kind::Usual => {
                let mut session = known.ok_or(ErrorCode::Unavailable)?;
                let plain = session.open(&ourselves.us, &sealed.bytes);
                let plain = plain.map_err(refused)?;
                (session, Opened { plain, used: None })
            }
        };
        let step = SecretStep {
            person: person.to_owned(),
            device,
            session: session.to_bytes(),
            used: opened.used,
            opened: Some((name, opened.plain.clone())),
        };
        self.0
            .store
            .step_secrets(vec![step])
            .await
            .map_err(internal)?;
        if sealed.kind == Kind::First {
            self.meet(person, &[(device, session.identity())]).await?;
        }
        if opened.used.is_some() {
            self.refill(&ourselves).await?;
        }
        Ok(opened.plain)
    }

    /// Nobody can begin a good session without a one-time key.
    async fn refill(&self, ourselves: &Ourselves) -> Result<(), ErrorCode> {
        let keys = self.0.store.secret_keys().await.map_err(internal)?;
        if keys.iter().filter(|key| key.once).count() >= FEW {
            return Ok(());
        }
        // Numbers of keys that are gone may still be in a message on its way.
        let last = keys.iter().map(|key| key.id).max().unwrap_or(0);
        let last = last.max(ourselves.signed + ONCE);
        let fresh = fresh_keys(last + 1..=last + ONCE)?;
        let kept = fresh.iter().map(|key| to_keep(key, true)).collect();
        self.0.store.add_secret_keys(kept).await.map_err(internal)?;
        let more = more_keys(&ourselves.us, &fresh);
        // Nobody can wait for an answer here: it would come on the same way.
        self.0.outbox.tell(MORE_KEYS, more);
        Ok(())
    }

    /// Opens those of the messages that are sealed. What cannot be opened stays as it is, with a line that says so.
    pub async fn open_all(&self, messages: &mut [IncomingMessage]) {
        for message in messages {
            let is_sealed =
                message.body == END_TO_END && message.conversation.kind == ConversationKind::Direct;
            let raw = message.raw.as_deref().filter(|_| is_sealed);
            let Some(sealed) = raw.and_then(read_sealed) else {
                continue;
            };
            let from = sealed.from.clone().unwrap_or_else(|| self.0.own.clone());
            let mut plain = Vec::new();
            for text in &sealed.texts {
                plain.push(self.open(&from, sealed.device, text).await.ok());
            }
            if let Some(content) = sealed.with(&plain) {
                message.kind = content.kind;
                message.body = content.body;
                message.attachment = content.attachment;
                message.quote = content.quote;
                message.mentions = content.mentions;
                message.styles = content.styles;
                message.raw = None;
            }
        }
    }

    /// Whether this was about sessions. Nothing here waits for the service.
    pub async fn hear(&self, cmd: u16, data: &Value) -> bool {
        if !matches!(cmd, BEGIN | ACKNOWLEDGE | PROCESSED) {
            return false;
        }
        for begun in read_begun(data) {
            if cmd == ACKNOWLEDGE {
                if !begun.text.is_empty() {
                    let _ = self.open(&begun.person, begun.device, &begun.text).await;
                }
            } else {
                self.answer(&begun).await;
            }
            self.0.outbox.tell(PROCESSED, processed(cmd, &begun));
        }
        true
    }

    /// Somebody wants to write to us in secret.
    async fn answer(&self, begun: &Begun) {
        let registration = self.registration().await;
        let opened = self.open(&begun.person, begun.device, &begun.text).await;
        let back = match opened {
            Ok(_) => self.back(begun).await,
            Err(error) => Err(error),
        };
        let back = back.ok();
        log::info!(
            "device {} has begun an encrypted conversation: {}",
            begun.device,
            back.is_some()
        );
        let told = acknowledge(begun, back.as_deref(), registration);
        self.0.outbox.tell(ACKNOWLEDGE, told);
    }

    async fn back(&self, begun: &Begun) -> Result<String, ErrorCode> {
        let _step = self.stepping().await;
        let ourselves = self.ourselves().await?.ok_or(ErrorCode::Internal)?;
        let mut session = self
            .session(&begun.person, begun.device)
            .await?
            .ok_or(ErrorCode::Internal)?;
        let hello = our_devices(&self.others().await?);
        let sealed = session.seal(&ourselves.us, hello.as_bytes());
        let sealed = wrap(&sealed.map_err(internal)?);
        let step = SecretStep {
            person: begun.person.clone(),
            device: begun.device,
            session: session.to_bytes(),
            ..SecretStep::default()
        };
        self.0
            .store
            .step_secrets(vec![step])
            .await
            .map_err(internal)?;
        Ok(sealed)
    }
}
