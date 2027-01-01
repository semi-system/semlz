use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use im_crypto::SessionKey;
use im_model::AccountId;
use im_store::DbKey;
use im_transport::{
    AuthorizedSession, Credentials, DeviceIdentity, Endpoints, Service, SessionProfile,
};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use url::Url;
use zeroize::Zeroizing;

use crate::{SecretError, SecretStore};

/// Marks the file and its format, and is authenticated along with the content.
const HEADER: &[u8; 4] = b"IMS1";
const NONCE_LEN: usize = 24;
const SESSION_FILE: &str = "session.bin";
const TEMPORARY_FILE: &str = "session.tmp";
const DATABASE_FILE: &str = "store.db";

/// Keeps one account's session, encrypted, in the account's folder. The one key it needs is in
/// the system's key store; the keys of the files are derived from it.
pub struct Vault {
    folder: PathBuf,
    entry: String,
    secrets: Arc<dyn SecretStore>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultError {
    /// There is data, but its key is gone. Nothing was changed.
    KeyMissing,
    KeyStore(SecretError),
    Damaged,
    Io,
}

impl From<std::io::Error> for VaultError {
    fn from(_: std::io::Error) -> Self {
        Self::Io
    }
}

impl From<SecretError> for VaultError {
    fn from(error: SecretError) -> Self {
        Self::KeyStore(error)
    }
}

impl Vault {
    pub fn new(folder: &Path, account: AccountId, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            folder: folder.into(),
            entry: format!("account-{account}"),
            secrets,
        }
    }

    /// The key of the account's database. Created on first use.
    pub fn db_key(&self) -> Result<DbKey, VaultError> {
        Ok(DbKey::from_bytes(*self.derive(b"database")?))
    }

    pub fn save(&self, session: &AuthorizedSession) -> Result<(), VaultError> {
        let cipher = XChaCha20Poly1305::new(&(*self.derive(b"session")?).into());
        let plain = Zeroizing::new(
            serde_json::to_vec(&Stored::from(session)).map_err(|_| VaultError::Damaged)?,
        );
        let mut nonce = [0; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| VaultError::Io)?;
        let payload = Payload {
            msg: &plain,
            aad: HEADER,
        };
        let sealed = cipher
            .encrypt(&XNonce::from(nonce), payload)
            .map_err(|_| VaultError::Damaged)?;

        // Written beside the old file and then swapped in, so one of the two is always whole.
        fs::create_dir_all(&self.folder)?;
        let temporary = self.folder.join(TEMPORARY_FILE);
        let mut file = File::create(&temporary)?;
        for part in [&HEADER[..], &nonce, &sealed] {
            file.write_all(part)?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, self.folder.join(SESSION_FILE))?;
        Ok(())
    }

    /// `None` if nobody is signed in.
    pub fn load(&self) -> Result<Option<AuthorizedSession>, VaultError> {
        let bytes = match fs::read(self.folder.join(SESSION_FILE)) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            bytes => bytes?,
        };
        let sealed = bytes
            .strip_prefix(HEADER)
            .and_then(|rest| rest.split_first_chunk::<NONCE_LEN>());
        let (nonce, msg) = sealed.ok_or(VaultError::Damaged)?;
        let cipher = XChaCha20Poly1305::new(&(*self.derive(b"session")?).into());
        let plain = cipher.decrypt(nonce.into(), Payload { msg, aad: HEADER });
        let plain = Zeroizing::new(plain.map_err(|_| VaultError::Damaged)?);
        let stored: Stored = serde_json::from_slice(&plain).map_err(|_| VaultError::Damaged)?;
        stored.restore().map(Some)
    }

    /// The key for pictures and files kept beside the database.
    pub fn media_key(&self) -> Result<Zeroizing<[u8; 32]>, VaultError> {
        self.derive(b"media")
    }

    /// Signs out on this machine. The database and its key stay.
    pub fn forget_session(&self) -> Result<(), VaultError> {
        for name in [SESSION_FILE, TEMPORARY_FILE] {
            match fs::remove_file(self.folder.join(name)) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// Makes the account's files unreadable for good.
    pub fn delete_keys(&self) -> Result<(), VaultError> {
        Ok(self.secrets.delete(&self.entry)?)
    }

    fn derive(&self, purpose: &[u8]) -> Result<Zeroizing<[u8; 32]>, VaultError> {
        let main = self.main_key()?;
        let mut key = Zeroizing::new([0; 32]);
        Hkdf::<Sha256>::new(None, &main)
            .expand(purpose, &mut *key)
            .expect("a valid length");
        Ok(key)
    }

    fn main_key(&self) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        if let Some(key) = self.secrets.get(&self.entry)? {
            return Ok(Zeroizing::new(key));
        }
        // A new key now would lock the existing files away for ever.
        if [SESSION_FILE, DATABASE_FILE]
            .iter()
            .any(|name| self.folder.join(name).exists())
        {
            return Err(VaultError::KeyMissing);
        }
        let mut key = Zeroizing::new(vec![0; 32]);
        getrandom::fill(&mut key).map_err(|_| VaultError::Io)?;
        self.secrets.set(&self.entry, &key)?;
        Ok(key)
    }
}

/// The session as it is written, independent of how the program arranges it.
#[derive(Serialize, Deserialize)]
struct Stored {
    uid: String,
    name: String,
    #[serde(default)]
    notes: Option<String>,
    key: Zeroizing<String>,
    cookies: Zeroizing<String>,
    device_id: String,
    first_launch_ms: i64,
    api_type: u32,
    api_version: u32,
    user_agent: String,
    computer_name: String,
    auth: Url,
    sockets: Vec<Url>,
    /// Called `friend` by the first version, which also looked for people in the wrong place.
    #[serde(alias = "friend")]
    profile: Vec<Url>,
    conversation: Vec<Url>,
    chat: Vec<Url>,
    group: Vec<Url>,
    #[serde(default)]
    file: Vec<Url>,
    #[serde(default)]
    sticker: Vec<Url>,
    #[serde(default)]
    reaction: Vec<Url>,
    #[serde(default)]
    label: Vec<Url>,
    #[serde(default)]
    board: Vec<Url>,
    #[serde(default)]
    friend_board: Vec<Url>,
    /// Not `friend`, which used to mean something else.
    #[serde(default)]
    friend_requests: Vec<Url>,
    #[serde(default)]
    ai: Vec<Url>,
    #[serde(default)]
    names: Vec<Url>,
    #[serde(default)]
    quick: Vec<Url>,
    #[serde(default)]
    call: Vec<Url>,
    #[serde(default)]
    numbers: Vec<Url>,
    #[serde(default)]
    backup: Vec<Url>,
    #[serde(default)]
    sealed: Vec<Url>,
    #[serde(default)]
    media_store: Vec<Url>,
}

impl From<&AuthorizedSession> for Stored {
    fn from(s: &AuthorizedSession) -> Self {
        let urls = |service| {
            s.endpoints
                .services
                .get(&service)
                .cloned()
                .unwrap_or_default()
        };
        Self {
            uid: s.remote_uid.clone(),
            name: s.display_name.clone(),
            notes: s.notes_id.clone(),
            key: s.key.to_base64(),
            cookies: s.credentials.header(),
            device_id: s.identity.device_id.clone(),
            first_launch_ms: s.identity.first_launch_ms,
            api_type: s.profile.api_type,
            api_version: s.profile.api_version,
            user_agent: s.profile.user_agent.clone(),
            computer_name: s.profile.computer_name.clone(),
            auth: s.endpoints.auth.clone(),
            sockets: s.endpoints.sockets.clone(),
            profile: urls(Service::Profile),
            conversation: urls(Service::Conversation),
            chat: urls(Service::Chat),
            group: urls(Service::Group),
            file: urls(Service::File),
            sticker: urls(Service::Sticker),
            reaction: urls(Service::Reaction),
            label: urls(Service::Label),
            board: urls(Service::Board),
            friend_board: urls(Service::FriendBoard),
            friend_requests: urls(Service::Friend),
            ai: urls(Service::Ai),
            names: urls(Service::Alias),
            quick: urls(Service::Quick),
            call: urls(Service::Call),
            numbers: urls(Service::Numbers),
            backup: urls(Service::Backup),
            sealed: urls(Service::Sealed),
            media_store: urls(Service::MediaStore),
        }
    }
}

impl Stored {
    fn restore(self) -> Result<AuthorizedSession, VaultError> {
        let services = [
            (Service::Profile, self.profile),
            (Service::Conversation, self.conversation),
            (Service::Chat, self.chat),
            (Service::Group, self.group),
            (Service::File, self.file),
            (Service::Sticker, self.sticker),
            (Service::Reaction, self.reaction),
            (Service::Label, self.label),
            (Service::Board, self.board),
            (Service::FriendBoard, self.friend_board),
            (Service::Friend, self.friend_requests),
            (Service::Ai, self.ai),
            (Service::Alias, self.names),
            (Service::Quick, self.quick),
            (Service::Call, self.call),
            (Service::Numbers, self.numbers),
            (Service::Backup, self.backup),
            (Service::Sealed, self.sealed),
            (Service::MediaStore, self.media_store),
        ];
        // An older version did not save them all.
        let services = services.map(|(service, urls)| match urls.is_empty() {
            true => (service, vec![crate::info::fallback(service)]),
            false => (service, urls),
        });
        Ok(AuthorizedSession {
            remote_uid: self.uid,
            display_name: self.name,
            notes_id: self.notes,
            key: SessionKey::from_base64(&self.key).map_err(|_| VaultError::Damaged)?,
            credentials: Credentials::from_header(&self.cookies),
            endpoints: Endpoints {
                auth: self.auth,
                sockets: self.sockets,
                services: services.into(),
            },
            identity: DeviceIdentity {
                device_id: self.device_id,
                first_launch_ms: self.first_launch_ms,
            },
            profile: SessionProfile {
                api_type: self.api_type,
                api_version: self.api_version,
                user_agent: self.user_agent,
                computer_name: self.computer_name,
            },
        })
    }
}
