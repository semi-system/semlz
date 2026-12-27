use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use im_auth::{SecretError, SecretStore, Vault, VaultError, new_identity};
use im_crypto::SessionKey;
use im_model::AccountId;
use im_transport::{AuthorizedSession, Credentials, Endpoints, Service, SessionProfile};
use url::Url;

#[derive(Default)]
struct Memory {
    secrets: Mutex<HashMap<String, Vec<u8>>>,
    denied: Mutex<bool>,
}

impl Memory {
    fn check(&self) -> Result<(), SecretError> {
        if *self.denied.lock().unwrap() {
            Err(SecretError::Denied)
        } else {
            Ok(())
        }
    }
}

impl SecretStore for Memory {
    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, SecretError> {
        self.check()?;
        Ok(self.secrets.lock().unwrap().get(name).cloned())
    }
    fn set(&self, name: &str, secret: &[u8]) -> Result<(), SecretError> {
        self.check()?;
        self.secrets
            .lock()
            .unwrap()
            .insert(name.into(), secret.into());
        Ok(())
    }
    fn delete(&self, name: &str) -> Result<(), SecretError> {
        self.check()?;
        self.secrets.lock().unwrap().remove(name);
        Ok(())
    }
}

const KEY: &str = "AAECAwQFBgcICQoLDA0ODw==";

fn session(uid: &str) -> AuthorizedSession {
    let mut credentials = Credentials::default();
    credentials.set("zpw_sek", "bi-mat-cua-phien");
    AuthorizedSession {
        remote_uid: uid.into(),
        display_name: "Tài khoản Thử".into(),
        notes_id: Some("1000999".into()),
        key: SessionKey::from_base64(KEY).unwrap(),
        credentials,
        endpoints: Endpoints {
            auth: Url::parse("https://wpa.chat.zalo.me").unwrap(),
            sockets: vec![Url::parse("wss://ws1-msg.chat.zalo.me").unwrap()],
            services: HashMap::new(),
        },
        identity: new_identity("TestAgent/1"),
        profile: SessionProfile::default(),
    }
}

fn vault(folder: &Path, account: AccountId, secrets: &Arc<Memory>) -> Vault {
    Vault::new(folder, account, secrets.clone())
}

#[test]
fn sessions_round_trip() {
    let folder = tempfile::tempdir().unwrap();
    let secrets = Arc::new(Memory::default());
    let vault = vault(folder.path(), AccountId::random(), &secrets);
    assert!(vault.load().unwrap().is_none());

    let saved = session("1000001");
    vault.save(&saved).unwrap();
    let loaded = vault.load().unwrap().unwrap();

    assert_eq!(
        (&loaded.remote_uid, &loaded.display_name),
        (&saved.remote_uid, &saved.display_name)
    );
    assert_eq!(&*loaded.key.to_base64(), KEY);
    assert_eq!(loaded.credentials.header(), saved.credentials.header());
    assert!(loaded.identity == saved.identity && loaded.profile == saved.profile);
    assert_eq!(loaded.endpoints.sockets, saved.endpoints.sockets);
}

#[test]
fn the_file_has_no_plain_text() {
    let folder = tempfile::tempdir().unwrap();
    let vault = vault(folder.path(), AccountId::random(), &Arc::default());
    let saved = session("1000001");
    vault.save(&saved).unwrap();
    let bytes = fs::read(folder.path().join("session.bin")).unwrap();
    for secret in [
        "bi-mat-cua-phien",
        "1000001",
        KEY,
        &saved.identity.device_id,
        "zpw_sek",
    ] {
        assert!(
            !bytes.windows(secret.len()).any(|w| w == secret.as_bytes()),
            "{secret}"
        );
    }
}

#[test]
fn accounts_use_different_keys() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let secrets = Arc::new(Memory::default());
    let (one, two) = (
        vault(a.path(), AccountId::random(), &secrets),
        vault(b.path(), AccountId::random(), &secrets),
    );
    one.save(&session("1")).unwrap();
    two.save(&session("2")).unwrap();
    assert_ne!(
        *one.db_key().unwrap().to_bytes(),
        *two.db_key().unwrap().to_bytes()
    );
    fs::copy(a.path().join("session.bin"), b.path().join("session.bin")).unwrap();
    assert_eq!(two.load().err(), Some(VaultError::Damaged));
}

#[test]
fn the_database_key_is_stable_and_not_the_session_key() {
    let folder = tempfile::tempdir().unwrap();
    let secrets = Arc::new(Memory::default());
    let account = AccountId::random();
    let first = vault(folder.path(), account, &secrets)
        .db_key()
        .unwrap()
        .to_bytes();
    assert_eq!(
        *vault(folder.path(), account, &secrets)
            .db_key()
            .unwrap()
            .to_bytes(),
        *first
    );
    let stored = secrets.secrets.lock().unwrap();
    assert_eq!(
        stored.len(),
        1,
        "one entry per account in the system's key store"
    );
    assert!(stored.values().all(|secret| secret[..] != first[..]));
}

#[test]
fn a_missing_key_is_an_error_and_files_are_kept() {
    let folder = tempfile::tempdir().unwrap();
    let secrets = Arc::new(Memory::default());
    let vault = vault(folder.path(), AccountId::random(), &secrets);
    vault.save(&session("1")).unwrap();
    fs::write(folder.path().join("store.db"), b"database").unwrap();
    let before = fs::read(folder.path().join("session.bin")).unwrap();
    secrets.secrets.lock().unwrap().clear();

    assert_eq!(vault.load().err(), Some(VaultError::KeyMissing));
    assert_eq!(vault.db_key().err(), Some(VaultError::KeyMissing));
    assert_eq!(vault.save(&session("1")), Err(VaultError::KeyMissing));
    assert!(
        secrets.secrets.lock().unwrap().is_empty(),
        "no new key that would lock the old data out"
    );
    assert_eq!(fs::read(folder.path().join("session.bin")).unwrap(), before);
}

#[test]
fn a_denied_key_store_is_an_error_and_files_are_kept() {
    let folder = tempfile::tempdir().unwrap();
    let secrets = Arc::new(Memory::default());
    let vault = vault(folder.path(), AccountId::random(), &secrets);
    vault.save(&session("1")).unwrap();
    *secrets.denied.lock().unwrap() = true;
    assert_eq!(
        vault.load().err(),
        Some(VaultError::KeyStore(SecretError::Denied))
    );
    assert_eq!(
        vault.save(&session("2")),
        Err(VaultError::KeyStore(SecretError::Denied))
    );
    *secrets.denied.lock().unwrap() = false;
    assert_eq!(vault.load().unwrap().unwrap().remote_uid, "1");
}

#[test]
fn an_interrupted_write_keeps_the_previous_session() {
    let folder = tempfile::tempdir().unwrap();
    let vault = vault(folder.path(), AccountId::random(), &Arc::default());
    vault.save(&session("1")).unwrap();
    // What is left when the machine stops while the new file is being written.
    fs::write(folder.path().join("session.tmp"), b"half").unwrap();
    assert_eq!(vault.load().unwrap().unwrap().remote_uid, "1");
    vault.save(&session("2")).unwrap();
    assert_eq!(vault.load().unwrap().unwrap().remote_uid, "2");
}

#[test]
fn damage_is_reported() {
    let folder = tempfile::tempdir().unwrap();
    let vault = vault(folder.path(), AccountId::random(), &Arc::default());
    vault.save(&session("1")).unwrap();
    let path = folder.path().join("session.bin");
    let good = fs::read(&path).unwrap();
    for position in [0, 10, good.len() - 1] {
        let mut bad = good.clone();
        bad[position] ^= 1;
        fs::write(&path, bad).unwrap();
        assert_eq!(
            vault.load().err(),
            Some(VaultError::Damaged),
            "byte {position}"
        );
    }
    fs::write(&path, b"").unwrap();
    assert_eq!(vault.load().err(), Some(VaultError::Damaged));
}

#[test]
fn signing_out_forgets_the_session_but_not_the_database_key() {
    let folder = tempfile::tempdir().unwrap();
    let secrets = Arc::new(Memory::default());
    let vault = vault(folder.path(), AccountId::random(), &secrets);
    vault.save(&session("1")).unwrap();
    let key = vault.db_key().unwrap().to_bytes();

    vault.forget_session().unwrap();
    assert!(vault.load().unwrap().is_none());
    assert_eq!(*vault.db_key().unwrap().to_bytes(), *key);
    vault.delete_keys().unwrap();
    assert!(secrets.secrets.lock().unwrap().is_empty());
}

#[test]
fn services_that_an_older_version_did_not_know_get_their_usual_address() {
    let folder = tempfile::tempdir().unwrap();
    let vault = vault(folder.path(), AccountId::random(), &Arc::default());
    vault.save(&session("1000001")).unwrap();
    let services = vault.load().unwrap().unwrap().endpoints.services;
    let reactions = &services[&Service::Reaction];
    assert_eq!(reactions[0].host_str(), Some("reaction.chat.zalo.me"));
    assert_eq!(services.len(), im_transport::Service::ALL.len());
}
