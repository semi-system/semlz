use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use im_model::{AccountId, ConversationId, ErrorCode, MessageRow};
use im_store::{Store, StoreError};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;

use crate::{Change, ChangeSet, PAGE_SIZE, Paging, RequestId, WINDOW_MAX};

/// The messages on screen: a window into one conversation of one account. Nothing else of any
/// conversation is kept in memory. Orders are carried out one by one, in the order given.
#[derive(Clone)]
pub(crate) struct View {
    window: Arc<Mutex<Option<Window>>>,
    orders: UnboundedSender<Order>,
    /// Tells that other messages are shown.
    turned: watch::Sender<()>,
}

struct Window {
    account: AccountId,
    conversation: ConversationId,
    store: Store,
    rows: Arc<Vec<MessageRow>>,
    /// Whether the window ends with the newest message, and so follows new ones.
    at_newest: bool,
}

enum Order {
    Page {
        request: RequestId,
        account: AccountId,
        conversation: ConversationId,
        store: Store,
        paging: Paging,
    },
    Changed {
        account: AccountId,
        conversations: Vec<ConversationId>,
    },
    Forget {
        account: AccountId,
    },
    Answer {
        request: RequestId,
        result: Result<(), ErrorCode>,
    },
}

impl View {
    /// The second part has to be run for as long as the view is used.
    pub(crate) fn new(changes: Arc<ChangeSet>) -> (Self, impl Future<Output = ()> + Send) {
        let (orders, waiting) = unbounded_channel();
        let view = Self {
            window: Arc::default(),
            orders,
            turned: watch::Sender::default(),
        };
        let worker = Worker {
            window: view.window.clone(),
            changes,
            turned: view.turned.clone(),
        };
        (view, worker.run(waiting))
    }

    pub(crate) fn rows(
        &self,
        account: &AccountId,
        conversation: &ConversationId,
    ) -> Arc<Vec<MessageRow>> {
        let window = lock(&self.window);
        let shown = window
            .as_ref()
            .filter(|w| w.account == *account && w.conversation == *conversation);
        shown.map(|w| w.rows.clone()).unwrap_or_default()
    }

    pub(crate) fn turned(&self) -> watch::Receiver<()> {
        self.turned.subscribe()
    }

    /// Who wrote what is shown of this account without having a picture, and where.
    pub(crate) fn faceless(&self, account: AccountId) -> Option<(ConversationId, Vec<String>)> {
        let window = lock(&self.window);
        let shown = window.as_ref().filter(|w| w.account == account)?;
        let nameless = |row: &&MessageRow| !row.outgoing && row.sender_avatar.is_empty();
        let people = shown.rows.iter().filter(nameless);
        let people = people.map(|row| row.sender_id.clone()).collect();
        Some((shown.conversation.clone(), people))
    }

    pub(crate) fn page(
        &self,
        request: RequestId,
        account: AccountId,
        conversation: ConversationId,
        store: Store,
        paging: Paging,
    ) {
        let _ = self.orders.send(Order::Page {
            request,
            account,
            conversation,
            store,
            paging,
        });
    }

    pub(crate) fn changed(&self, account: AccountId, conversations: Vec<ConversationId>) {
        if !conversations.is_empty() {
            let _ = self.orders.send(Order::Changed {
                account,
                conversations,
            });
        }
    }

    /// Announces the result of a command once the window shows what was ordered before.
    pub(crate) fn answer(&self, request: RequestId, result: Result<(), ErrorCode>) {
        let _ = self.orders.send(Order::Answer { request, result });
    }

    pub(crate) fn forget(&self, account: AccountId) {
        let _ = self.orders.send(Order::Forget { account });
    }
}

struct Worker {
    window: Arc<Mutex<Option<Window>>>,
    changes: Arc<ChangeSet>,
    turned: watch::Sender<()>,
}

impl Worker {
    async fn run(self, mut waiting: UnboundedReceiver<Order>) {
        while let Some(order) = waiting.recv().await {
            match order {
                Order::Page {
                    request,
                    account,
                    conversation,
                    store,
                    paging,
                } => {
                    let result = self.page(account, conversation, store, paging).await;
                    self.changes.mark(Change::CommandDone { request, result });
                }
                Order::Changed {
                    account,
                    conversations,
                } => self.update(account, &conversations).await,
                Order::Answer { request, result } => {
                    self.changes.mark(Change::CommandDone { request, result });
                }
                Order::Forget { account } => {
                    let mut window = lock(&self.window);
                    if window.as_ref().is_some_and(|w| w.account == account) {
                        *window = None;
                    }
                }
            }
        }
    }

    async fn page(
        &self,
        account: AccountId,
        conversation: ConversationId,
        store: Store,
        paging: Paging,
    ) -> Result<(), ErrorCode> {
        let internal = |_: StoreError| ErrorCode::Internal;
        if paging == Paging::Newest {
            let rows = store
                .window(&conversation, None, PAGE_SIZE)
                .await
                .map_err(internal)?;
            self.show(Window {
                account,
                conversation,
                store,
                rows: Arc::new(rows),
                at_newest: true,
            });
            return Ok(());
        }
        if let Paging::Around(local_id) = paging {
            let rows = store
                .window_around(&conversation, local_id, PAGE_SIZE)
                .await
                .map_err(internal)?;
            if rows.is_empty() {
                return Err(ErrorCode::NotFound);
            }
            self.show(Window {
                account,
                conversation,
                store,
                rows: Arc::new(rows),
                at_newest: false,
            });
            return Ok(());
        }
        let old = self
            .rows_of(account, &conversation)
            .ok_or(ErrorCode::NotFound)?;
        let (mut rows, mut at_newest) = (old.0.to_vec(), old.1);
        let moved = match paging {
            Paging::Older => {
                let before = rows.first().map(position);
                let older = store
                    .window(&conversation, before, PAGE_SIZE)
                    .await
                    .map_err(internal)?;
                let moved = !older.is_empty();
                rows.splice(0..0, older);
                at_newest &= rows.len() <= WINDOW_MAX;
                rows.truncate(WINDOW_MAX);
                moved
            }
            _ => {
                let after = rows.last().map_or((i64::MIN, i64::MIN), position);
                let newer = store
                    .window_after(&conversation, after, PAGE_SIZE)
                    .await
                    .map_err(internal)?;
                at_newest |= newer.len() < PAGE_SIZE;
                let moved = !newer.is_empty();
                rows.extend(newer);
                rows.drain(..rows.len().saturating_sub(WINDOW_MAX));
                moved
            }
        };
        if moved {
            self.show(Window {
                account,
                conversation,
                store,
                rows: Arc::new(rows),
                at_newest,
            });
        } else if let Some(window) = lock(&self.window).as_mut() {
            window.at_newest = at_newest;
        }
        Ok(())
    }

    /// Reads the shown rows again, and new ones if the window follows them.
    async fn update(&self, account: AccountId, changed: &[ConversationId]) {
        let shown = {
            let window = lock(&self.window);
            window
                .as_ref()
                .filter(|w| w.account == account && changed.contains(&w.conversation))
                .map(|w| {
                    (
                        w.conversation.clone(),
                        w.store.clone(),
                        w.rows.clone(),
                        w.at_newest,
                    )
                })
        };
        let Some((conversation, store, old, at_newest)) = shown else {
            return;
        };
        let rows = if at_newest {
            // Confirmed messages take the server's time and may move, so look for the oldest row
            // that was shown, wherever it is now, and show everything from there on.
            let Ok(mut rows) = store.window(&conversation, None, WINDOW_MAX).await else {
                return;
            };
            // In a short conversation everything is shown already, so nothing older can be left out.
            if old.len() >= PAGE_SIZE {
                let shown = |row: &MessageRow| old.iter().any(|o| o.local_id == row.local_id);
                rows.drain(..rows.iter().position(shown).unwrap_or(0));
            }
            rows
        } else {
            let Some(first) = old.first() else { return };
            let start = (first.ts_ms, first.local_id - 1);
            let Ok(rows) = store.window_after(&conversation, start, old.len()).await else {
                return;
            };
            rows
        };
        if rows != *old {
            self.show(Window {
                account,
                conversation,
                store,
                rows: Arc::new(rows),
                at_newest,
            });
        }
    }

    fn rows_of(
        &self,
        account: AccountId,
        conversation: &ConversationId,
    ) -> Option<(Arc<Vec<MessageRow>>, bool)> {
        let window = lock(&self.window);
        let shown = window
            .as_ref()
            .filter(|w| w.account == account && w.conversation == *conversation)?;
        Some((shown.rows.clone(), shown.at_newest))
    }

    fn show(&self, window: Window) {
        let change = Change::Messages(window.account, window.conversation.clone());
        *lock(&self.window) = Some(window);
        self.changes.mark(change);
        self.turned.send_replace(());
    }
}

fn position(row: &MessageRow) -> (i64, i64) {
    (row.ts_ms, row.local_id)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
