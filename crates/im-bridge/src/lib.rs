//! The only door between Rust and C++. Converts types and stops panics; holds no logic.

mod convert;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Once};

use cxx::UniquePtr;
use im_engine::{Engine, RequestId, Waker};
use im_model::{AccountId, ConversationId, ErrorCode};

use convert::{change_item, conversation_item, message_item, parse_key};

#[cxx::bridge(namespace = "im::ffi")]
mod ffi {
    struct ConversationItem {
        key: String,
        title: String,
        preview: String,
        last_ts_ms: i64,
        unread: u32,
    }

    struct MessageItem {
        local_id: i64,
        sender_name: String,
        body: String,
        ts_ms: i64,
        outgoing: bool,
        supported: bool,
        state: MessageState,
    }

    enum MessageState {
        Sending,
        Sent,
        Failed,
        Uncertain,
    }

    enum ChangeKind {
        Accounts,
        Conversations,
        Messages,
        CommandDone,
    }

    /// Fields that do not apply to `kind` are empty. `error` is 0 on success.
    struct ChangeItem {
        kind: ChangeKind,
        account: String,
        conversation: String,
        request: u64,
        error: u8,
    }

    enum TestHook {
        Panic,
        KeepMarking,
        OutliveClient,
    }

    unsafe extern "C++" {
        include!("UiWaker.h");
        #[namespace = ""]
        type UiWaker;
        fn wake(self: &UiWaker);
    }

    extern "Rust" {
        type Core;
        fn new_demo_core(
            waker: UniquePtr<UiWaker>,
            conversations: u32,
            messages: u32,
        ) -> Result<Box<Core>>;
        fn accounts(self: &Core) -> Vec<String>;
        fn conversations(self: &Core, account: &str) -> Vec<ConversationItem>;
        fn message_window(self: &Core, account: &str, conversation: &str) -> Vec<MessageItem>;
        fn take_changes(self: &Core) -> Vec<ChangeItem>;
        fn open_conversation(self: &Core, account: &str, conversation: &str) -> u64;
        fn load_older(self: &Core, account: &str, conversation: &str) -> u64;
        fn load_newer(self: &Core, account: &str, conversation: &str) -> u64;
        fn run_test_hook(self: &Core, hook: TestHook) -> u64;
    }
}

struct QtWaker(UniquePtr<ffi::UiWaker>);

// SAFETY: `UiWaker::wake` is documented as callable from any thread and locks its own state;
// the pointer is owned here and freed once, by whichever thread drops the engine last.
unsafe impl Send for QtWaker {}
// SAFETY: see above; `wake` takes a shared reference and synchronises internally.
unsafe impl Sync for QtWaker {}

impl Waker for QtWaker {
    fn wake(&self) {
        self.0.wake();
    }
}

pub struct Core {
    engine: Arc<Engine>,
}

fn new_demo_core(
    waker: UniquePtr<ffi::UiWaker>,
    conversations: u32,
    messages: u32,
) -> Result<Box<Core>, &'static str> {
    log_panics_without_their_message();
    if waker.is_null() {
        return Err("no waker");
    }
    guard(|| {
        let engine = Engine::demo(
            Arc::new(QtWaker(waker)),
            conversations as usize,
            messages as usize,
        );
        Box::new(Core {
            engine: Arc::new(engine),
        })
    })
    .ok_or("the engine could not start")
}

impl Core {
    fn accounts(&self) -> Vec<String> {
        guard(|| {
            self.engine
                .accounts()
                .iter()
                .map(AccountId::to_string)
                .collect()
        })
        .unwrap_or_default()
    }

    fn conversations(&self, account: &str) -> Vec<ffi::ConversationItem> {
        guard(|| {
            let Ok(account) = account.parse() else {
                return Vec::new();
            };
            let list = self.engine.conversations(&account);
            list.iter().map(conversation_item).collect()
        })
        .unwrap_or_default()
    }

    fn message_window(&self, account: &str, conversation: &str) -> Vec<ffi::MessageItem> {
        guard(|| {
            let (Ok(account), Some(id)) = (account.parse(), parse_key(conversation)) else {
                return Vec::new();
            };
            let window = self.engine.message_window(&account, &id);
            window.iter().map(message_item).collect()
        })
        .unwrap_or_default()
    }

    fn take_changes(&self) -> Vec<ffi::ChangeItem> {
        guard(|| {
            self.engine
                .take_changes()
                .into_iter()
                .map(change_item)
                .collect()
        })
        .unwrap_or_default()
    }

    fn open_conversation(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::open_conversation)
    }

    fn load_older(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::load_older)
    }

    fn load_newer(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::load_newer)
    }

    fn command(
        &self,
        account: &str,
        conversation: &str,
        run: impl FnOnce(&Engine, &AccountId, &ConversationId) -> RequestId,
    ) -> RequestId {
        guard(|| match (account.parse(), parse_key(conversation)) {
            (Ok(account), Some(id)) => run(&self.engine, &account, &id),
            _ => self.engine.reject(ErrorCode::NotFound),
        })
        .unwrap_or_else(|| self.engine.reject(ErrorCode::Internal))
    }

    #[cfg(feature = "test-hooks")]
    fn run_test_hook(&self, hook: ffi::TestHook) -> RequestId {
        if hook == ffi::TestHook::KeepMarking {
            let engine = Arc::downgrade(&self.engine);
            std::thread::spawn(move || {
                while let Some(engine) = engine.upgrade() {
                    engine.reject(ErrorCode::Rejected);
                }
            });
            return 0;
        }
        if hook == ffi::TestHook::OutliveClient {
            let engine = self.engine.clone();
            std::thread::spawn(move || {
                let start = std::time::Instant::now();
                while start.elapsed() < std::time::Duration::from_millis(50) {
                    engine.reject(ErrorCode::Rejected);
                    engine.take_changes();
                }
            });
            return 0;
        }
        guard(|| panic!("secret message text"))
            .unwrap_or_else(|| self.engine.reject(ErrorCode::Internal))
    }

    #[cfg(not(feature = "test-hooks"))]
    fn run_test_hook(&self, _: ffi::TestHook) -> RequestId {
        self.engine.reject(ErrorCode::Rejected)
    }
}

/// A panic must not cross into C++, where it would end the process.
fn guard<T>(run: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(run)).ok()
}

/// Panic messages can quote user data, so only the source location is logged.
fn log_panics_without_their_message() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            if let Some(place) = info.location() {
                eprintln!("internal error at {}:{}", place.file(), place.line());
            }
        }));
    });
}
