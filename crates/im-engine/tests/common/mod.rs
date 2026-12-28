#![allow(dead_code)] // Not every test file uses every helper.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use im_auth::{SecretError, SecretStore};
use im_engine::{
    AccountInfo, AccountStatus, Change, Engine, EngineConfig, LoginState, RequestId, Waker,
};
use im_model::{AccountId, ConversationId, ConversationKind, ErrorCode, MessageRow};
use im_testserver::TestServer;
use im_transport::{HttpClient, SessionProfile};
use tempfile::TempDir;

/// A key store that can be locked.
#[derive(Default)]
pub struct Memory {
    pub keys: Mutex<HashMap<String, Vec<u8>>>,
    pub locked: AtomicBool,
}

impl Memory {
    pub fn lock(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    fn open(&self) -> Result<MutexGuard<'_, HashMap<String, Vec<u8>>>, SecretError> {
        if self.locked.load(Ordering::SeqCst) {
            return Err(SecretError::Denied);
        }
        Ok(self.keys.lock().unwrap())
    }
}

impl SecretStore for Memory {
    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, SecretError> {
        Ok(self.open()?.get(name).cloned())
    }
    fn set(&self, name: &str, secret: &[u8]) -> Result<(), SecretError> {
        self.open()?.insert(name.into(), secret.into());
        Ok(())
    }
    fn delete(&self, name: &str) -> Result<(), SecretError> {
        self.open()?.remove(name);
        Ok(())
    }
}

struct NoWaker;

impl Waker for NoWaker {
    fn wake(&self) {}
}

/// An engine with its server, folder and key store, which outlive a restart of the engine.
pub struct World {
    pub server: TestServer,
    pub folder: TempDir,
    pub secrets: Arc<Memory>,
    /// From the next start on.
    pub sound: im_engine::Output,
    pub openh264: Option<im_engine::OpenH264File>,
    engine: Option<Engine>,
    done: Mutex<HashMap<RequestId, Result<(), ErrorCode>>>,
}

pub const ANH: &str = "1000002";

impl World {
    pub fn new() -> Self {
        let server = TestServer::start();
        server.add_user("1000001", "An", &[(ANH, "Đỗ Ngọc Ánh")]);
        server.add_user("2000001", "Bình", &[(ANH, "Ánh (cơ quan)")]);
        let mut world = Self {
            server,
            folder: tempfile::tempdir().unwrap(),
            secrets: Arc::default(),
            sound: im_engine::Output::Nowhere,
            openh264: None,
            engine: None,
            done: Mutex::default(),
        };
        world.start();
        world
    }

    pub fn start(&mut self) {
        let config = EngineConfig {
            data_dir: self.folder.path().into(),
            auth_url: self.server.url(),
            password_url: self.server.url(),
            profile: SessionProfile::default(),
            secrets: self.secrets.clone(),
            http: HttpClient::for_tests("TestAgent/1", Duration::from_secs(5)),
            sound: self.sound,
            updates: self.server.updates(),
            openh264: self.openh264.clone(),
            relay: self.server.relay_address(),
        };
        self.engine = Some(Engine::new(config, Arc::new(NoWaker)).unwrap());
    }

    pub fn stop(&mut self) {
        self.engine = None;
    }

    pub fn restart(&mut self) {
        self.stop();
        self.start();
    }

    pub fn engine(&self) -> &Engine {
        self.engine.as_ref().unwrap()
    }

    /// Signs in with a code and waits until the account is online.
    pub fn sign_in(&self, uid: &str) -> AccountId {
        let before: Vec<_> = self.engine().account_infos().iter().map(|a| a.id).collect();
        self.server.scan_as(uid);
        let login = self.engine().start_login(None);
        wait("login", || {
            self.engine().login_state(login) == Some(LoginState::Authorized)
        });
        let name = if uid == "1000001" { "An" } else { "Bình" };
        let find = || {
            let infos = self.engine().account_infos();
            infos
                .into_iter()
                .find(|a| a.display_name == name && a.status == AccountStatus::Online)
        };
        // It may be connecting again by the time somebody looks a second time.
        let mut found = None;
        wait("the account to be online", || {
            found = found.take().or_else(find);
            found.is_some()
        });
        // What is pushed from here on is news and not part of the first look at the queue.
        wait("the queue to be read", || self.server.queue_reads(uid) > 0);
        let id = found.unwrap().id;
        assert!(before.len() <= self.engine().account_infos().len());
        id
    }

    pub fn info(&self, account: AccountId) -> AccountInfo {
        self.engine()
            .account_infos()
            .into_iter()
            .find(|a| a.id == account)
            .expect("no such account")
    }

    pub fn wait_status(&self, account: AccountId, status: AccountStatus) {
        wait(&format!("{status:?}"), || {
            self.info(account).status == status
        });
    }

    /// Waits for a command's answer.
    pub fn answer(&self, request: RequestId) -> Result<(), ErrorCode> {
        let start = Instant::now();
        // Looks without a pause: what a command did has to be visible the moment it is answered.
        loop {
            let mut done = self.done.lock().unwrap();
            for change in self.engine().take_changes() {
                if let Change::CommandDone { request, result } = change {
                    done.insert(request, result);
                }
            }
            if let Some(result) = done.remove(&request) {
                return result;
            }
            drop(done);
            assert!(start.elapsed() < Duration::from_secs(20), "no answer");
            std::thread::yield_now();
        }
    }

    pub fn open(&self, account: AccountId, id: &ConversationId) -> Arc<Vec<MessageRow>> {
        self.answer(self.engine().open_conversation(&account, id))
            .unwrap();
        self.engine().message_window(&account, id)
    }

    pub fn folder_of(&self, account: AccountId) -> PathBuf {
        self.folder
            .path()
            .join("accounts")
            .join(account.to_string())
    }
}

pub fn with(uid: &str) -> ConversationId {
    ConversationId {
        kind: ConversationKind::Direct,
        remote_id: uid.into(),
    }
}

pub fn bodies(rows: &[MessageRow]) -> Vec<&str> {
    rows.iter().map(|row| &*row.body).collect()
}

/// # Panics
/// If it takes longer than 20 seconds.
pub fn wait(what: &str, mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "waited too long for {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
