//! Connects the feature modules and presents them to the interface.

mod changes;
mod demo;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use im_model::{AccountId, ConversationId, ConversationSummary, ErrorCode, MessageRow};

pub use changes::{Change, ChangeSet, RequestId, Waker};
use demo::Demo;

/// Messages added by one load.
pub const PAGE_SIZE: usize = 50;
/// Messages of one conversation held in memory at a time.
pub const WINDOW_MAX: usize = 200;

/// Every method returns at once. Commands answer with a [`Change::CommandDone`].
pub struct Engine {
    changes: ChangeSet,
    next_request: AtomicU64,
    demo: Demo,
    summaries: Arc<Vec<ConversationSummary>>,
    windows: Mutex<HashMap<ConversationId, Window>>,
}

struct Window {
    range: Range<usize>,
    rows: Arc<Vec<MessageRow>>,
}

impl Engine {
    /// An engine that serves generated conversations and never touches the network.
    pub fn demo(waker: Arc<dyn Waker>, conversations: usize, messages: usize) -> Self {
        let demo = Demo::new(conversations, messages);
        Self {
            changes: ChangeSet::new(waker),
            next_request: AtomicU64::new(1),
            summaries: Arc::new(demo.summaries()),
            demo,
            windows: Mutex::default(),
        }
    }

    pub fn accounts(&self) -> Vec<AccountId> {
        vec![self.demo.account()]
    }

    /// Newest first.
    pub fn conversations(&self, account: &AccountId) -> Arc<Vec<ConversationSummary>> {
        if *account == self.demo.account() {
            self.summaries.clone()
        } else {
            Arc::default()
        }
    }

    /// Starts over at the newest messages, also when the conversation is already open. Success
    /// always announces the messages, because whoever opens a conversation has none yet.
    pub fn open_conversation(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        if self.demo.position(account, id).is_some() {
            self.windows().remove(id);
        }
        let end = self.demo.message_count();
        self.show(account, id, |_| Some(end.saturating_sub(PAGE_SIZE)..end))
    }

    /// Past [`WINDOW_MAX`] the newest messages leave the window.
    pub fn load_older(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        self.show(account, id, |open| {
            let Range { start, end } = open?;
            let start = start.saturating_sub(PAGE_SIZE);
            Some(start..end.min(start + WINDOW_MAX))
        })
    }

    /// Past [`WINDOW_MAX`] the oldest messages leave the window.
    pub fn load_newer(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        let last = self.demo.message_count();
        self.show(account, id, |open| {
            let Range { start, end } = open?;
            let end = (end + PAGE_SIZE).min(last);
            Some(start.max(end.saturating_sub(WINDOW_MAX))..end)
        })
    }

    /// Oldest first. Empty until the conversation has been opened.
    pub fn message_window(&self, account: &AccountId, id: &ConversationId) -> Arc<Vec<MessageRow>> {
        if *account != self.demo.account() {
            return Arc::default();
        }
        self.windows()
            .get(id)
            .map(|w| w.rows.clone())
            .unwrap_or_default()
    }

    /// Answers a command that could not be carried out.
    pub fn reject(&self, error: ErrorCode) -> RequestId {
        let request = self.next_request();
        self.changes.mark(Change::CommandDone {
            request,
            result: Err(error),
        });
        request
    }

    pub fn take_changes(&self) -> Vec<Change> {
        self.changes.take()
    }

    fn show(
        &self,
        account: &AccountId,
        id: &ConversationId,
        next: impl FnOnce(Option<Range<usize>>) -> Option<Range<usize>>,
    ) -> RequestId {
        let request = self.next_request();
        let result = self
            .move_window(account, id, next)
            .ok_or(ErrorCode::NotFound);
        if result == Ok(true) {
            self.changes.mark(Change::Messages(*account, id.clone()));
        }
        self.changes.mark(Change::CommandDone {
            request,
            result: result.map(|_| ()),
        });
        request
    }

    /// Whether the window moved, or `None` if there is no such conversation.
    fn move_window(
        &self,
        account: &AccountId,
        id: &ConversationId,
        next: impl FnOnce(Option<Range<usize>>) -> Option<Range<usize>>,
    ) -> Option<bool> {
        let index = self.demo.position(account, id)?;
        let mut windows = self.windows();
        let current = windows.get(id).map(|w| w.range.clone());
        let range = next(current.clone())?;
        if current.as_ref() == Some(&range) {
            return Some(false);
        }
        let rows = Arc::new(self.demo.rows(index, range.clone()));
        windows.insert(id.clone(), Window { range, rows });
        Some(true)
    }

    fn next_request(&self) -> RequestId {
        self.next_request.fetch_add(1, Ordering::Relaxed)
    }

    fn windows(&self) -> MutexGuard<'_, HashMap<ConversationId, Window>> {
        self.windows.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
