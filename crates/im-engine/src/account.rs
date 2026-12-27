use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use im_auth::{Vault, refresh};
use im_chat::realtime::{self, LinkState, RealtimeEvent, Settings};
use im_chat::{ClientIds, SendOutcome, parse_stored, preload, send};
use im_contacts::fetch_directory;
use im_model::{
    AccountId, Contact, Content, ConversationId, ConversationSummary, ErrorCode, MessageRow,
    MessageState, Quote,
};
use im_store::{ReactionEvent, Store, StoreError};
use im_transport::{AuthorizedSession, HttpClient};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::media::{Gates, Media};
use crate::view::View;
use crate::{Change, ChangeSet, RequestId};

const STOP_WITHIN: Duration = Duration::from_secs(5);
/// To be raised whenever messages can be shown that an earlier version could not.
const READER: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    Connecting,
    Online,
    Offline,
    /// Signed out, here or by the server. The history can be read; a new scan continues.
    Expired,
    /// Its files or its key cannot be opened. Nothing was changed.
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountInfo {
    pub id: AccountId,
    pub display_name: String,
    pub status: AccountStatus,
    pub unread: u32,
    /// Whether the list of conversations can be believed. False while a new account is filled.
    pub complete: bool,
}

/// What all accounts share.
#[derive(Clone)]
pub(crate) struct Tools {
    pub(crate) http: HttpClient,
    pub(crate) changes: Arc<ChangeSet>,
    pub(crate) view: View,
    pub(crate) gates: Arc<Gates>,
}

/// Everything that belongs to one account. Nothing of it is reachable from another.
pub(crate) struct Account {
    pub(crate) id: AccountId,
    pub(crate) folder: PathBuf,
    pub(crate) vault: Vault,
    http: HttpClient,
    changes: Arc<ChangeSet>,
    view: View,
    gates: Arc<Gates>,
    client_ids: ClientIds,
    /// The message whose request is on its way, or 0.
    in_flight: AtomicU64,
    state: Mutex<State>,
}

struct State {
    name: String,
    status: AccountStatus,
    filled: bool,
    store: Option<Store>,
    conversations: Arc<Vec<ConversationSummary>>,
    contacts: Arc<Vec<Contact>>,
    running: Option<Running>,
    media: Option<Arc<Media>>,
    /// Present while the server can be asked for something.
    session: Option<Arc<AuthorizedSession>>,
    /// A session that has ended but may still be tidying up.
    ending: Option<Running>,
}

/// A session at work. Cancelling it ends all of its tasks.
#[derive(Clone)]
struct Running {
    cancel: CancellationToken,
    tasks: TaskTracker,
    outbox: UnboundedSender<Outgoing>,
}

pub(crate) enum Outgoing {
    New {
        request: RequestId,
        to: ConversationId,
        content: Box<Content>,
        /// The local id of the message that is answered.
        reply_to: Option<i64>,
    },
    Retry {
        request: RequestId,
        local_id: i64,
    },
}

struct Delivery {
    to: ConversationId,
    client_id: u64,
    content: Content,
}

impl Account {
    pub(crate) fn new(
        id: AccountId,
        folder: PathBuf,
        name: String,
        vault: Vault,
        tools: Tools,
    ) -> Arc<Self> {
        let state = State {
            name,
            status: AccountStatus::Connecting,
            filled: false,
            store: None,
            conversations: Arc::default(),
            contacts: Arc::default(),
            running: None,
            media: None,
            session: None,
            ending: None,
        };
        let client_ids = ClientIds::default();
        Arc::new(Self {
            id,
            folder,
            vault,
            http: tools.http,
            changes: tools.changes,
            view: tools.view,
            gates: tools.gates,
            client_ids,
            in_flight: AtomicU64::new(0),
            state: Mutex::new(state),
        })
    }

    pub(crate) fn info(&self) -> AccountInfo {
        let state = self.lock();
        AccountInfo {
            id: self.id,
            display_name: state.name.clone(),
            status: state.status,
            unread: unread(&state.conversations),
            complete: state.filled || !state.conversations.is_empty(),
        }
    }

    pub(crate) fn conversations(&self) -> Arc<Vec<ConversationSummary>> {
        self.lock().conversations.clone()
    }

    pub(crate) fn contacts(&self) -> Arc<Vec<Contact>> {
        self.lock().contacts.clone()
    }

    /// Reads the names again and announces them if they are different.
    async fn reload_contacts(&self) {
        let Some(store) = self.store() else { return };
        let Ok(contacts) = store.contacts().await else {
            return;
        };
        let changed = {
            let mut state = self.lock();
            let changed = *state.contacts != contacts;
            state.contacts = Arc::new(contacts);
            changed
        };
        if changed {
            self.changes.mark(Change::Contacts(self.id));
        }
    }

    pub(crate) fn media(&self) -> Option<Arc<Media>> {
        self.lock().media.clone()
    }

    pub(crate) fn store(&self) -> Option<Store> {
        self.lock().store.clone()
    }

    pub(crate) fn set_name(&self, name: &str) {
        self.lock().name = name.into();
    }

    pub(crate) fn set_status(&self, status: AccountStatus) {
        let changed = std::mem::replace(&mut self.lock().status, status) != status;
        if changed {
            log::info!("an account is now {status:?}");
            self.changes.mark(Change::Accounts);
        }
    }

    /// Opens the database if it is not open yet.
    pub(crate) async fn open_store(self: &Arc<Self>) -> Result<(), ErrorCode> {
        if self.store().is_some() {
            return Ok(());
        }
        let account = self.clone();
        let opened = spawn_blocking(move || {
            std::fs::create_dir_all(&account.folder).ok()?;
            let key = account.vault.db_key().ok()?;
            let store = Store::open(&account.folder.join("store.db"), &key).ok()?;
            let key = account.vault.media_key().ok()?;
            let (http, gates) = (account.http.clone(), account.gates.clone());
            Some((store, Media::new(&account.folder, &key, http, gates)))
        });
        let opened = opened.await.ok().flatten();
        let (store, media) = opened.ok_or(ErrorCode::Unavailable)?;
        self.lock().media = Some(Arc::new(media));
        let _ = store.reparse(READER, parse_stored).await;
        self.lock().store = Some(store);
        self.reload().await;
        self.reload_contacts().await;
        Ok(())
    }

    /// Continues where the application left off.
    pub(crate) async fn restore(self: Arc<Self>) {
        if self.open_store().await.is_err() {
            return self.set_status(AccountStatus::Unavailable);
        }
        let account = self.clone();
        match spawn_blocking(move || account.vault.load()).await {
            Ok(Ok(Some(session))) => self.run(session, true),
            Ok(Ok(None)) => self.set_status(AccountStatus::Expired),
            _ => self.set_status(AccountStatus::Unavailable),
        }
    }

    /// Starts working with a session. `stored` tells that it is an old one, whose addresses may
    /// have changed since.
    pub(crate) fn run(self: &Arc<Self>, session: AuthorizedSession, stored: bool) {
        let Some(store) = self.store() else { return };
        let (outbox, mut orders) = mpsc::unbounded_channel();
        let running = Running {
            cancel: CancellationToken::new(),
            tasks: TaskTracker::new(),
            outbox,
        };
        {
            let mut state = self.lock();
            debug_assert!(state.running.is_none(), "stop the previous session first");
            state.running = Some(running.clone());
        }
        self.set_status(AccountStatus::Connecting);
        let (account, work) = (self.clone(), running.clone());
        running.tasks.spawn(async move {
            let cancel = work.cancel.clone();
            let working = account.work(session, stored, &store, &mut orders, &work);
            cancel.run_until_cancelled(working).await;
            account.wind_down(&store, &mut orders).await;
        });
    }

    async fn work(
        self: &Arc<Self>,
        session: AuthorizedSession,
        stored: bool,
        store: &Store,
        orders: &mut UnboundedReceiver<Outgoing>,
        running: &Running,
    ) {
        let (deliveries, to_deliver) = mpsc::unbounded_channel();
        let me = Me {
            uid: session.remote_uid.clone(),
            name: session.display_name.clone(),
        };
        // What is typed appears at once, even if connecting takes long.
        tokio::join!(
            self.accept(orders, deliveries, store, &me),
            self.connect(session, stored, store, to_deliver, running),
        );
    }

    async fn connect(
        self: &Arc<Self>,
        mut session: AuthorizedSession,
        stored: bool,
        store: &Store,
        to_deliver: UnboundedReceiver<Delivery>,
        running: &Running,
    ) {
        if stored {
            match refresh(&self.http, &mut session).await {
                Ok(()) => session = self.save(session).await,
                Err(ErrorCode::SessionExpired) => return self.expire(),
                Err(_) => {} // Probably offline. The old addresses are the best we have.
            }
        }
        let session = Arc::new(session);
        self.lock().session = Some(session.clone());
        let (events, news) = mpsc::channel(64);
        let link = realtime::run(
            self.http.clone(),
            session.clone(),
            store.clone(),
            events,
            running.cancel.child_token(),
            Settings::default(),
        );
        tokio::join!(
            link,
            self.follow(news),
            self.fill(&session, store),
            self.deliver(to_deliver, &session, store),
        );
    }

    /// Leaves nothing half done: what was not sent says so, and what was typed too late to be
    /// kept goes back to the person.
    async fn wind_down(&self, store: &Store, orders: &mut UnboundedReceiver<Outgoing>) {
        self.lock().session = None;
        orders.close();
        while let Ok(order) = orders.try_recv() {
            let (Outgoing::New { request, .. } | Outgoing::Retry { request, .. }) = order;
            let result = Err(ErrorCode::SessionExpired);
            self.view.answer(request, result);
        }
        self.interrupt(store).await;
        self.refresh_shown().await;
    }

    async fn interrupt(&self, store: &Store) {
        let in_flight = self.in_flight.swap(0, Ordering::SeqCst);
        let _ = store
            .interrupt_sends((in_flight != 0).then_some(in_flight))
            .await;
    }

    async fn save(self: &Arc<Self>, session: AuthorizedSession) -> AuthorizedSession {
        let account = self.clone();
        let saved = spawn_blocking(move || {
            // If this fails the session still works; only the next start needs a new refresh.
            let _ = account.vault.save(&session);
            session
        });
        saved.await.expect("saving does not panic")
    }

    /// Turns what the connection reports into what the interface sees.
    async fn follow(&self, mut news: mpsc::Receiver<RealtimeEvent>) {
        while let Some(event) = news.recv().await {
            let mut changed = Vec::new();
            let mut next = Some(event);
            // Take everything that is waiting, so that a burst causes one refresh.
            while let Some(event) = next {
                match event {
                    RealtimeEvent::Link(LinkState::Connecting) => {
                        self.set_status(AccountStatus::Connecting)
                    }
                    RealtimeEvent::Link(LinkState::Online) => {
                        self.set_status(AccountStatus::Online)
                    }
                    RealtimeEvent::Link(LinkState::Offline { .. }) => {
                        self.set_status(AccountStatus::Offline)
                    }
                    RealtimeEvent::Link(LinkState::Expired) => self.expire(),
                    RealtimeEvent::Stored(conversations) => changed.extend(conversations),
                }
                next = news.try_recv().ok();
            }
            if !changed.is_empty() {
                self.refresh_views(changed).await;
            }
        }
    }

    /// Names and latest messages, for an account that is new here or was away for long.
    async fn fill(&self, session: &AuthorizedSession, store: &Store) {
        let (names, messages) = tokio::join!(
            fetch_directory(&self.http, session),
            preload(&self.http, session)
        );
        if [names.as_ref().err(), messages.as_ref().err()]
            .contains(&Some(&ErrorCode::SessionExpired))
        {
            return self.expire();
        }
        // Either may be missing: the live connection brings the messages, and senders have names.
        if let Ok(names) = names {
            let _ = store.upsert_titles(names).await;
            self.reload_contacts().await;
        }
        let changed = match messages {
            Ok(messages) => store.apply(messages, None).await.unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        self.refresh_views(changed).await;
        self.lock().filled = true;
        self.changes.mark(Change::Accounts);
    }

    /// Puts messages into their conversations at once, in the order they were typed.
    async fn accept(
        &self,
        orders: &mut UnboundedReceiver<Outgoing>,
        deliveries: UnboundedSender<Delivery>,
        store: &Store,
        me: &Me,
    ) {
        while let Some(order) = orders.recv().await {
            let client_id = self.client_ids.next();
            let (request, delivery) = match order {
                Outgoing::New {
                    request,
                    to,
                    mut content,
                    reply_to,
                } => {
                    if let Some(original) = reply_to {
                        content.quote = quote(store, &to, original, me).await;
                        if content.quote.is_none() {
                            self.view.answer(request, Err(ErrorCode::NotFound));
                            continue;
                        }
                    }
                    let now_ms = i64::try_from(client_id).unwrap_or(i64::MAX);
                    let inserted = store
                        .insert_outgoing(&to, client_id, &content, now_ms)
                        .await;
                    (request, inserted.map(|_| Some((to, *content))))
                }
                Outgoing::Retry { request, local_id } => {
                    (request, store.retry(local_id, client_id).await)
                }
            };
            let result = match delivery {
                Ok(Some((to, content))) => {
                    self.refresh_views(vec![to.clone()]).await;
                    let _ = deliveries.send(Delivery {
                        to,
                        client_id,
                        content,
                    });
                    Ok(())
                }
                Ok(None) => Err(ErrorCode::NotFound),
                Err(_) => Err(ErrorCode::Internal),
            };
            self.view.answer(request, result);
        }
    }

    /// One after the other, so that they arrive in order.
    async fn deliver(
        &self,
        mut waiting: UnboundedReceiver<Delivery>,
        session: &AuthorizedSession,
        store: &Store,
    ) {
        while let Some(Delivery {
            to,
            client_id,
            content,
        }) = waiting.recv().await
        {
            self.in_flight.store(client_id, Ordering::SeqCst);
            let quoted = match &content.quote {
                Some(quote) => store.find(&to, &quote.server_id).await.ok().flatten(),
                None => None,
            };
            let message = im_chat::Outgoing {
                to: &to,
                client_id,
                content: &content,
                quoted: quoted.as_ref(),
            };
            let outcome = send(&self.http, session, &message).await;
            let (state, server_id) = match &outcome {
                SendOutcome::Accepted { server_id } => (MessageState::Sent, server_id.as_deref()),
                SendOutcome::Rejected(_) => (MessageState::Failed, None),
                SendOutcome::Uncertain => (MessageState::Uncertain, None),
            };
            let _ = store.set_outgoing_state(client_id, state, server_id).await;
            self.in_flight.store(0, Ordering::SeqCst);
            self.refresh_views(vec![to]).await;
            if outcome == SendOutcome::Rejected(ErrorCode::SessionExpired) {
                self.expire();
            }
        }
    }

    /// The server ended the session. Its tasks are cancelled; the history stays open.
    fn expire(&self) {
        {
            let mut state = self.lock();
            state.session = None;
            if let Some(running) = state.running.take() {
                running.cancel.cancel();
                state.ending = Some(running);
            }
        }
        self.set_status(AccountStatus::Expired);
    }

    /// Hands a message to the running session.
    pub(crate) fn send(&self, order: Outgoing) -> Result<(), ErrorCode> {
        let state = self.lock();
        let running = state.running.as_ref().ok_or(ErrorCode::SessionExpired)?;
        running
            .outbox
            .send(order)
            .map_err(|_| ErrorCode::SessionExpired)
    }

    /// Ends the session's tasks and waits for them.
    pub(crate) async fn stop(&self) {
        let ending: Vec<_> = {
            let mut state = self.lock();
            state.session = None;
            [state.running.take(), state.ending.take()]
                .into_iter()
                .flatten()
                .collect()
        };
        for running in ending {
            running.cancel.cancel();
            running.tasks.close();
            let _ = timeout(STOP_WITHIN, running.tasks.wait()).await;
        }
        if let Some(store) = self.store() {
            self.interrupt(&store).await;
        }
    }

    fn session(&self) -> Result<Arc<AuthorizedSession>, ErrorCode> {
        let state = self.lock();
        let missing = match state.status {
            AccountStatus::Expired | AccountStatus::Unavailable => ErrorCode::SessionExpired,
            _ => ErrorCode::Network,
        };
        state.session.clone().ok_or(missing)
    }

    async fn message(
        &self,
        local_id: i64,
    ) -> Result<(Store, ConversationId, MessageRow), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        let found = store.message(local_id).await.map_err(internal)?;
        let (conversation, row) = found.ok_or(ErrorCode::NotFound)?;
        Ok((store, conversation, row))
    }

    /// Reacts with an icon, or takes back all reactions if it is empty.
    pub(crate) async fn react(&self, local_id: i64, icon: String) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let (store, conversation, row) = self.message(local_id).await?;
        let server_id = row.server_id.ok_or(ErrorCode::Rejected)?;
        im_chat::send_reaction(
            &self.http,
            &session,
            &conversation,
            self.client_ids.next(),
            &server_id,
            row.client_id.unwrap_or(0),
            &icon,
        )
        .await?;
        let event = ReactionEvent {
            conversation: conversation.clone(),
            server_id,
            user_id: session.remote_uid.clone(),
            icon,
            mine: true,
            ts_ms: None,
        };
        store
            .apply_reactions(vec![event], None)
            .await
            .map_err(internal)?;
        self.refresh_views(vec![conversation]).await;
        Ok(())
    }

    /// Takes back one of our own messages for everyone.
    pub(crate) async fn recall(&self, local_id: i64) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let (store, conversation, row) = self.message(local_id).await?;
        let (true, Some(server_id), Some(client_id)) = (row.outgoing, row.server_id, row.client_id)
        else {
            return Err(ErrorCode::Rejected);
        };
        let request_id = self.client_ids.next();
        im_chat::recall(
            &self.http,
            &session,
            &conversation,
            request_id,
            &server_id,
            client_id,
        )
        .await?;
        store.mark_recalled(local_id).await.map_err(internal)?;
        self.refresh_views(vec![conversation]).await;
        Ok(())
    }

    /// Removes a message from this account, but not from others.
    pub(crate) async fn hide(&self, local_id: i64) -> Result<(), ErrorCode> {
        let (store, conversation, row) = self.message(local_id).await?;
        if row.state == MessageState::Sending {
            return Err(ErrorCode::Rejected);
        }
        // What never reached the server is only here.
        if let Some(server_id) = row.server_id {
            let session = self.session()?;
            let owner = if row.outgoing {
                &session.remote_uid
            } else {
                &row.sender_id
            };
            im_chat::hide(
                &self.http,
                &session,
                &conversation,
                self.client_ids.next(),
                &server_id,
                row.client_id.unwrap_or(0),
                owner,
            )
            .await?;
        }
        store.hide(local_id).await.map_err(internal)?;
        self.refresh_views(vec![conversation]).await;
        Ok(())
    }

    pub(crate) async fn close_store(&self) {
        let store = self.lock().store.take();
        if let Some(store) = store {
            let _ = store.close().await;
        }
    }

    pub(crate) async fn mark_read(&self, id: &ConversationId) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        store.mark_read(id).await.map_err(internal)?;
        self.reload().await;
        Ok(())
    }

    /// Brings the open window up to date after sends were interrupted.
    pub(crate) async fn refresh_shown(&self) {
        let all = self.conversations().iter().map(|c| c.id.clone()).collect();
        self.refresh_views(all).await;
    }

    async fn refresh_views(&self, changed: Vec<ConversationId>) {
        self.reload().await;
        self.view.changed(self.id, changed);
    }

    /// Reads the conversation list again and announces it if it is different.
    pub(crate) async fn reload(&self) {
        let Some(store) = self.store() else { return };
        let Ok(list) = store.conversations().await else {
            return;
        };
        let (changed, unread_changed) = {
            let mut state = self.lock();
            let old = std::mem::replace(&mut state.conversations, Arc::new(list));
            (
                old != state.conversations,
                unread(&old) != unread(&state.conversations),
            )
        };
        if changed {
            self.changes.mark(Change::Conversations(self.id));
        }
        if unread_changed {
            self.changes.mark(Change::Accounts);
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Me {
    uid: String,
    name: String,
}

fn internal(_: StoreError) -> ErrorCode {
    ErrorCode::Internal
}

/// Only a message that others can find by both of its ids can be answered.
async fn quote(store: &Store, to: &ConversationId, original: i64, me: &Me) -> Option<Quote> {
    let (conversation, row) = store.message(original).await.ok()??;
    if conversation != *to {
        return None;
    }
    let (sender_id, sender_name) = if row.outgoing {
        (me.uid.clone(), me.name.clone())
    } else {
        (row.sender_id, row.sender_name)
    };
    Some(Quote {
        kind: row.kind,
        server_id: row.server_id?,
        client_id: row.client_id?.to_string(),
        sender_id,
        sender_name,
        text: row.body,
    })
}

fn unread(conversations: &[ConversationSummary]) -> u32 {
    conversations
        .iter()
        .map(|c| c.unread)
        .fold(0, u32::saturating_add)
}
