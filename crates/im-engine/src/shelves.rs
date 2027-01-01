//! What groups share, as the service keeps it: also what was sent before this computer knew the group. Only asked for
//! when somebody looks at what a group shares, and only kept in memory.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use im_model::{ConversationId, ConversationKind, MessageKind, MessageRow};
use im_store::{Shared, Store};

use crate::Change;
use crate::account::Account;

/// What is new arrives as messages, so there is no hurry.
const GOOD_FOR: Duration = Duration::from_secs(600);

type Key = (ConversationId, Shared);

#[derive(Default)]
struct Shelf {
    rows: Vec<MessageRow>,
    /// Where the next page begins, if there is one.
    next: Option<String>,
    asked: Option<Instant>,
    is_busy: bool,
}

#[derive(Default)]
pub(crate) struct Shelves(Mutex<HashMap<Key, Shelf>>);

impl Shelves {
    fn lock(&self) -> MutexGuard<'_, HashMap<Key, Shelf>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The page that has to be asked for to show so many, if there is one: the first is `None`.
    fn begin(&self, key: &Key, limit: usize) -> Option<Option<String>> {
        let mut shelves = self.lock();
        let shelf = shelves.entry(key.clone()).or_default();
        if shelf.is_busy {
            return None;
        }
        let is_old = shelf.asked.is_none_or(|asked| asked.elapsed() > GOOD_FOR);
        let page = match &shelf.next {
            _ if is_old => None,
            Some(next) if shelf.rows.len() < limit => Some(next.clone()),
            _ => return None,
        };
        shelf.is_busy = true;
        Some(page)
    }

    /// Returns whether there is something else to show. After a failure nothing is asked again for a while.
    fn end(&self, key: &Key, page: Option<&str>, found: Option<Page>) -> bool {
        let mut shelves = self.lock();
        let shelf = shelves.entry(key.clone()).or_default();
        shelf.is_busy = false;
        shelf.asked = Some(Instant::now());
        let Some((rows, next)) = found else {
            shelf.next = None;
            return false;
        };
        shelf.next = next;
        if page.is_some() {
            shelf.rows.extend(rows);
            return true;
        }
        let is_new = shelf.rows != rows;
        shelf.rows = rows;
        is_new
    }

    fn rows(&self, key: &Key) -> Vec<MessageRow> {
        let shelves = self.lock();
        shelves.get(key).map_or_else(Vec::new, |s| s.rows.clone())
    }
}

type Page = (Vec<MessageRow>, Option<String>);

impl Account {
    /// Adds what only the service has to what is here. The first time it is asked in the background, and the
    /// conversation is marked as changed when it has answered.
    pub(crate) async fn with_shelf(
        self: &Arc<Self>,
        store: &Store,
        id: &ConversationId,
        what: Shared,
        limit: usize,
        mut rows: Vec<MessageRow>,
    ) -> Vec<MessageRow> {
        let kind = match what {
            Shared::Files => MessageKind::File,
            Shared::Links => MessageKind::Link,
            Shared::Pictures => return rows,
        };
        if id.kind != ConversationKind::Group {
            return rows;
        }
        let key = (id.clone(), what);
        if let Some(page) = self.shelves.begin(&key, limit) {
            let (account, key) = (self.clone(), key.clone());
            tokio::spawn(async move { account.fill_shelf(key, kind, page).await });
        }
        for row in self.shelves.rows(&key) {
            // Whatever is known here is shown from here, or was removed or taken back.
            let server_id = row.server_id.as_deref().unwrap_or_default();
            if matches!(store.find(id, server_id).await, Ok(None)) {
                rows.push(row);
            }
        }
        rows.sort_by_key(|row| Reverse(row.ts_ms));
        rows.truncate(limit);
        rows
    }

    async fn fill_shelf(&self, key: Key, kind: MessageKind, page: Option<String>) {
        let group = &key.0.remote_id;
        let found = match self.session() {
            Ok(session) => {
                im_chat::shared_in_group(&self.http, &session, group, kind, page.as_deref())
                    .await
                    .ok()
            }
            Err(_) => None,
        };
        if self.shelves.end(&key, page.as_deref(), found) {
            self.changes.mark(Change::Messages(self.id, key.0));
        }
    }
}
