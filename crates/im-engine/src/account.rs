use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use im_auth::{Vault, refresh};
use im_chat::Heard;
use im_chat::encrypted::Parcel;
use im_chat::realtime::{self, LinkState, ReadyFile, RealtimeEvent, Settings};
use im_chat::{ClientIds, Recalled, Secrets, SendOutcome, parse_stored, preload, send};
use im_contacts::{Directory, FriendAct, LabelChange, code_of, fetch_arrangement, fetch_directory};
use im_crypto::attached::{put_together, seal_file, take_apart};
use im_media::{Frame, LocalFile, decode, to_jpeg};
use im_model::{
    AccountId, Arrangement, Attachment, Contact, Content, ConversationId, ConversationKind,
    ConversationSummary, ErrorCode, GroupInfo, Label, MessageKind, MessageRow, MessageState,
    OWN_NOTES, Quote, Upload,
};
use im_store::{IncomingMessage, ReactionEvent, Store, StoreError};
use im_transport::{AuthorizedSession, HttpClient};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::watch;
use tokio::task::spawn_blocking;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use url::Url;

use crate::calls::Calls;
use crate::history::History;
use crate::media::{FILM_LIMIT, Gates, Media, RECORDING};
use crate::shelves::Shelves;
use crate::stickers::Stickers;
use crate::view::View;
use crate::{Change, ChangeSet, RequestId, lock};

const STOP_WITHIN: Duration = Duration::from_secs(5);
const READY_WITHIN: Duration = Duration::from_secs(30);
const HEARD_WITHIN: Duration = Duration::from_secs(40);
/// How long to wait before looking again whether a message has reached its end. The clock may be set.
const LOOK_AGAIN: Duration = Duration::from_secs(600);
/// How long a text may be late. Whoever wrote "good night" does not want it to arrive in the morning.
const LATE_MS: i64 = 5 * 60 * 1000;
/// While something waits for its time. A computer that has slept may have missed it.
const LOOK_AT_CLOCK: Duration = Duration::from_secs(20);
/// To be raised whenever messages can be shown that an earlier version could not.
const READER: u32 = 9;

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
    /// By what others know the person, or empty while nobody is signed in.
    pub person: String,
    pub display_name: String,
    /// The address of a picture, or empty.
    pub avatar: String,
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
    pub(crate) calls: Arc<Calls>,
}

/// Everything that belongs to one account. Nothing of it is reachable from another.
pub(crate) struct Account {
    pub(crate) id: AccountId,
    pub(crate) folder: PathBuf,
    pub(crate) vault: Vault,
    pub(crate) http: HttpClient,
    pub(crate) changes: Arc<ChangeSet>,
    view: View,
    gates: Arc<Gates>,
    calls: Arc<Calls>,
    client_ids: ClientIds,
    pub(crate) stickers: Stickers,
    /// The last message in each conversation of which others know that we have seen it.
    rearranged: tokio::sync::Notify,
    /// There may be a message that ends earlier than all others.
    ending: tokio::sync::Notify,
    /// Friends or groups came, went or changed.
    acquainted: tokio::sync::Notify,
    /// Somebody may be shown who is no friend.
    met: tokio::sync::Notify,
    /// There is a connection again.
    linked: tokio::sync::Notify,
    appointments: tokio::sync::Notify,
    /// Held while the labels are read, changed and written.
    labelling: tokio::sync::Mutex<()>,
    /// How often something was arranged from here. Held while the lists are written.
    arranged: tokio::sync::Mutex<u64>,
    /// Held while the lists are read from the database and shown, so that an older reading never replaces
    /// a newer one.
    reloading: tokio::sync::Mutex<()>,
    told: Mutex<HashMap<ConversationId, String>>,
    pub(crate) history: History,
    secrets: Mutex<Option<Secrets>>,
    /// The people whose conversations with us are encrypted.
    sealed: Mutex<HashSet<String>>,
    /// Those of them whose keys are not what they were.
    doubted: Mutex<HashSet<String>>,
    /// The messages whose requests are on their way, or 0: one of text and one with a file.
    in_flight: [AtomicU64; 2],
    /// Files that wait for their turn or are being uploaded, by the local id of the message.
    transfers: Mutex<HashMap<i64, Transfer>>,
    /// Addresses of uploaded files that nobody has asked for yet.
    ready: watch::Sender<Vec<ReadyFile>>,
    /// What the service has made out in recordings.
    heard: watch::Sender<Vec<Heard>>,
    /// What groups share, as the service told.
    pub(crate) shelves: Shelves,
    state: Mutex<State>,
}

struct State {
    name: String,
    avatar: String,
    status: AccountStatus,
    filled: bool,
    store: Option<Store>,
    conversations: Arc<Vec<ConversationSummary>>,
    contacts: Arc<Vec<Contact>>,
    labels: Arc<Vec<Label>>,
    /// The digits for what is hidden, as the server keeps them. Empty if there are none.
    hidden_pin: String,
    /// Whether the user has a box for conversations that matter less.
    two_boxes: bool,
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
        /// To be answered, unless another message is the last of the command.
        request: Option<RequestId>,
        to: ConversationId,
        content: Box<Content>,
        /// The local id of the message that is answered.
        reply_to: Option<i64>,
        /// Whether it has to stay behind the files that were sent before it.
        with_files: bool,
    },
    Retry {
        /// To be answered, if somebody has asked for it.
        request: Option<RequestId>,
        local_id: i64,
    },
}

struct Transfer {
    cancel: CancellationToken,
    done: u64,
    all: u64,
}

/// Text does not wait for files, so they have a line of their own.
struct Lines {
    texts: UnboundedSender<Delivery>,
    files: UnboundedSender<Delivery>,
}

struct Delivery {
    local_id: i64,
    to: ConversationId,
    client_id: u64,
    content: Content,
}

/// The name under which their ids are kept.
const REFUSED_OFFICIALS: &str = "refused officials";

/// A message that we sent: its local id, the one at the server, and the number it was sent with.
type Ours = (i64, String, u64);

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
            avatar: String::new(),
            store: None,
            conversations: Arc::default(),
            contacts: Arc::default(),
            labels: Arc::default(),
            hidden_pin: String::new(),
            two_boxes: false,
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
            calls: tools.calls,
            client_ids,
            stickers: Stickers::default(),
            rearranged: tokio::sync::Notify::new(),
            ending: tokio::sync::Notify::new(),
            acquainted: tokio::sync::Notify::new(),
            met: tokio::sync::Notify::new(),
            linked: tokio::sync::Notify::new(),
            appointments: tokio::sync::Notify::new(),
            labelling: tokio::sync::Mutex::default(),
            arranged: tokio::sync::Mutex::default(),
            reloading: tokio::sync::Mutex::default(),
            told: Mutex::default(),
            history: History::default(),
            secrets: Mutex::default(),
            sealed: Mutex::default(),
            doubted: Mutex::default(),
            in_flight: Default::default(),
            transfers: Mutex::default(),
            ready: watch::Sender::default(),
            heard: watch::Sender::default(),
            shelves: Shelves::default(),
            state: Mutex::new(state),
        })
    }

    pub(crate) fn info(&self) -> AccountInfo {
        let session = self.session();
        let state = self.lock();
        AccountInfo {
            id: self.id,
            person: session.map_or_else(|_| String::new(), |session| session.remote_uid.clone()),
            display_name: state.name.clone(),
            avatar: state.avatar.clone(),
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

    pub(crate) fn labels(&self) -> Arc<Vec<Label>> {
        self.lock().labels.clone()
    }

    pub(crate) async fn set_pinned(
        &self,
        id: &ConversationId,
        pinned: bool,
    ) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let pinned = im_contacts::set_pinned(&self.http, &session, id, pinned).await?;
        let pinned = Some(pinned);
        self.arrange(Arrangement {
            pinned,
            ..Arrangement::default()
        })
        .await
    }

    pub(crate) async fn mute(&self, id: &ConversationId, seconds: i64) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let muted = im_contacts::mute(&self.http, &session, id, seconds, now_ms()).await?;
        let muted = Some(muted);
        self.arrange(Arrangement {
            muted,
            ..Arrangement::default()
        })
        .await
    }

    pub(crate) async fn set_label(
        &self,
        id: &ConversationId,
        label: Option<i64>,
    ) -> Result<(), ErrorCode> {
        let session = self.session()?;
        // The server takes all labels at once, so two changes must not overlap.
        let _guard = self.labelling.lock().await;
        let labels = im_contacts::set_label(&self.http, &session, id, label).await?;
        let labels = Some(labels);
        self.arrange(Arrangement {
            labels,
            ..Arrangement::default()
        })
        .await
    }

    pub(crate) async fn change_label(&self, change: LabelChange) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let _guard = self.labelling.lock().await;
        let labels = im_contacts::change_label(&self.http, &session, change, now_ms()).await?;
        let labels = Some(labels);
        self.arrange(Arrangement {
            labels,
            ..Arrangement::default()
        })
        .await
    }

    pub(crate) async fn set_marked(
        &self,
        id: &ConversationId,
        marked: bool,
    ) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let marked = im_contacts::set_marked(&self.http, &session, id, marked, now_ms()).await?;
        let marked = Some(marked);
        self.arrange(Arrangement {
            marked,
            ..Arrangement::default()
        })
        .await
    }

    pub(crate) fn has_two_boxes(&self) -> bool {
        self.lock().two_boxes
    }

    /// Into the box for those that matter less, or out of it.
    pub(crate) async fn set_aside(
        &self,
        id: &ConversationId,
        is_aside: bool,
    ) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let aside = im_contacts::set_aside(&self.http, &session, id, is_aside, now_ms()).await?;
        let aside = Some(aside);
        self.arrange(Arrangement {
            aside,
            ..Arrangement::default()
        })
        .await
    }

    pub(crate) async fn set_two_boxes(&self, on: bool) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let aside = Some(im_contacts::set_two_boxes(&self.http, &session, on).await?);
        self.arrange(Arrangement {
            aside,
            ..Arrangement::default()
        })
        .await
    }

    pub(crate) fn has_hidden_pin(&self) -> bool {
        !self.lock().hidden_pin.is_empty()
    }

    pub(crate) fn opens_hidden(&self, digits: &str) -> bool {
        let pin = im_contacts::pin_as_kept(digits);
        pin.is_some_and(|pin| pin == self.lock().hidden_pin)
    }

    pub(crate) async fn set_hidden(
        &self,
        id: &ConversationId,
        hidden: bool,
    ) -> Result<(), ErrorCode> {
        let session = self.session()?;
        if hidden && !self.has_hidden_pin() {
            return Err(ErrorCode::NotFound);
        }
        let hidden = im_contacts::set_hidden(&self.http, &session, id, hidden).await?;
        let hidden = Some(hidden);
        self.arrange(Arrangement {
            hidden,
            ..Arrangement::default()
        })
        .await
    }

    pub(crate) async fn set_hidden_pin(&self, old: &str, new: &str) -> Result<(), ErrorCode> {
        let session = self.session()?;
        if self.has_hidden_pin() && !self.opens_hidden(old) {
            return Err(ErrorCode::Rejected);
        }
        let hidden = im_contacts::set_hidden_pin(&self.http, &session, new).await?;
        let hidden = Some(hidden);
        self.arrange(Arrangement {
            hidden,
            ..Arrangement::default()
        })
        .await
    }

    pub(crate) async fn set_lifetime(
        &self,
        id: &ConversationId,
        lifetime_ms: i64,
    ) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let lifetimes = im_contacts::set_lifetime(&self.http, &session, id, lifetime_ms).await?;
        let lifetimes = Some(lifetimes);
        self.arrange(Arrangement {
            lifetimes,
            ..Arrangement::default()
        })
        .await
    }

    /// Removes messages at the end of their time, for as long as the account works.
    async fn keep_ending(&self, store: &Store) {
        loop {
            let left = match store.next_expiry().await {
                Ok(Some(end_ms)) => u64::try_from(end_ms - now_ms()).unwrap_or(0),
                _ => u64::MAX,
            };
            if left == 0 {
                let changed = store.expire(now_ms()).await.unwrap_or_default();
                if !changed.is_empty() {
                    self.refresh_views(changed).await;
                    continue;
                }
            }
            // At least a moment, should the database refuse.
            let wait = Duration::from_millis(left).clamp(Duration::from_millis(100), LOOK_AGAIN);
            let _ = timeout(wait, self.ending.notified()).await;
        }
    }

    /// Sends texts when their time has come, for as long as the account works.
    async fn keep_appointments(&self, store: &Store) {
        loop {
            let waiting = store.waiting_later().await.unwrap_or_default();
            let mut wait = if waiting.is_empty() {
                LOOK_AGAIN
            } else {
                LOOK_AT_CLOCK
            };
            for one in waiting {
                let left = one.due_ms - now_ms();
                if left > 0 {
                    wait = wait.min(Duration::from_millis(left.unsigned_abs()));
                    break;
                }
                if left < -LATE_MS {
                    let _ = store.miss_later(one.id).await;
                    self.changes.mark(Change::Later(self.id));
                } else if self.session().is_ok() && self.lock().status == AccountStatus::Online {
                    let _ = self.send_later_now(one.id).await;
                } else {
                    wait = Duration::from_secs(1);
                    break;
                }
            }
            let wait = wait.max(Duration::from_millis(20));
            let _ = timeout(wait, self.appointments.notified()).await;
        }
    }

    /// Sends one before its time, or after it was missed.
    pub(crate) async fn send_later_now(&self, id: i64) -> Result<(), ErrorCode> {
        // Without a session it stays where it is.
        self.session()?;
        let store = self.store().ok_or(ErrorCode::Internal)?;
        let client_id = self.client_ids.next();
        let now_ms = i64::try_from(client_id).unwrap_or(i64::MAX);
        let moved = store.move_later(id, client_id, now_ms).await;
        let moved = moved.map_err(internal)?;
        let (to, local_id) = moved.ok_or(ErrorCode::NotFound)?;
        self.changes.mark(Change::Later(self.id));
        let request = None;
        let sent = self.send(Outgoing::Retry { request, local_id });
        if sent.is_err() {
            // The session has just ended. The message says that it was not sent.
            self.refresh_views(vec![to]).await;
        }
        sent
    }

    pub(crate) async fn send_later(
        &self,
        to: &ConversationId,
        due_ms: i64,
        content: Content,
    ) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        let added = store.add_later(to, due_ms, content).await;
        added.map_err(internal)?;
        self.changes.mark(Change::Later(self.id));
        self.appointments.notify_one();
        Ok(())
    }

    pub(crate) async fn remove_later(&self, id: i64) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        store.take_later(id).await.map_err(internal)?;
        self.changes.mark(Change::Later(self.id));
        Ok(())
    }

    pub(crate) async fn befriend(&self, person: &str, act: FriendAct) -> Result<(), ErrorCode> {
        let session = self.session()?;
        im_contacts::befriend(&self.http, &session, person, &act).await?;
        if let FriendAct::BlockOfficial | FriendAct::UnblockOfficial = act {
            let refused = matches!(act, FriendAct::BlockOfficial);
            self.refuse_officials(&[person.to_owned()], refused).await?;
            // The service says yes to both, but nothing in its answers tells that it keeps to it. Silence it does keep.
            let of = ConversationId {
                kind: ConversationKind::Direct,
                remote_id: person.to_owned(),
            };
            return self.mute(&of, if refused { -1 } else { 0 }).await;
        }
        if matches!(
            act,
            FriendAct::Ask(_) | FriendAct::TakeBack | FriendAct::Reject | FriendAct::Dismiss { .. }
        ) {
            self.changes.mark(Change::Contacts(self.id));
            return Ok(());
        }
        self.reload_directory(&session).await
    }

    /// Which official accounts are blocked. The service tells when that changes, but not how it is.
    pub(crate) async fn refused_officials(&self) -> Vec<String> {
        let Some(store) = self.store() else {
            return Vec::new();
        };
        let kept = store.kept(REFUSED_OFFICIALS).await.ok().flatten();
        let kept = kept.map(|ids| ids.split_whitespace().map(Into::into).collect());
        kept.unwrap_or_default()
    }

    pub(crate) async fn refuse_officials(
        &self,
        ids: &[String],
        refused: bool,
    ) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        let mut all = self.refused_officials().await;
        all.retain(|id| !ids.contains(id));
        if refused {
            all.extend_from_slice(ids);
        }
        store
            .keep(REFUSED_OFFICIALS, &all.join(" "))
            .await
            .map_err(internal)?;
        self.changes.mark(Change::Contacts(self.id));
        Ok(())
    }

    /// The list has to be right the moment something is answered that changes it.
    pub(crate) async fn reload_directory(
        &self,
        session: &AuthorizedSession,
    ) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        if let Ok(directory) = fetch_directory(&self.http, session).await {
            self.keep_directory(&store, directory).await;
        }
        self.changes.mark(Change::Contacts(self.id));
        Ok(())
    }

    /// Rows with the names that we gave to people. What stands in them depends on where they came from.
    pub(crate) fn with_own_names_in(&self, rows: Arc<Vec<MessageRow>>) -> Arc<Vec<MessageRow>> {
        let contacts = self.contacts();
        let known = own_names(&contacts);
        let is_wrong = |id: &str, name: &str| known.get(id).is_some_and(|known| *known != name);
        let is_right = rows.iter().all(|row| {
            let quote = row.quote.as_ref();
            (row.outgoing || !is_wrong(&row.sender_id, &row.sender_name))
                && !quote.is_some_and(|quote| is_wrong(&quote.sender_id, &quote.sender_name))
        });
        if is_right {
            return rows;
        }
        let mut rows = Arc::unwrap_or_clone(rows);
        for row in &mut rows {
            if let Some(name) = known.get(&*row.sender_id).filter(|_| !row.outgoing) {
                row.sender_name.clone_from(name);
            }
            if let Some(quote) = &mut row.quote
                && let Some(name) = known.get(&*quote.sender_id)
            {
                quote.sender_name.clone_from(name);
            }
        }
        Arc::new(rows)
    }

    /// Members under the names that we gave them.
    pub(crate) fn with_own_names(&self, mut group: GroupInfo) -> GroupInfo {
        let contacts = self.contacts();
        let known = own_names(&contacts);
        for member in &mut group.members {
            if let Some(name) = known.get(&*member.id) {
                member.name.clone_from(name);
            }
        }
        group
    }

    pub(crate) fn changes(&self) -> &ChangeSet {
        &self.changes
    }

    pub(crate) async fn members(&self, group: &str) -> Result<Vec<Contact>, ErrorCode> {
        im_contacts::fetch_members(&self.http, &*self.session()?, group).await
    }

    pub(crate) async fn names_of(&self, people: &[String]) -> Vec<(String, String)> {
        match self.session() {
            Ok(session) => {
                let (found, _) = im_contacts::strangers(&self.http, &session, people).await;
                let names = found.into_iter().map(|person| (person.id, person.name));
                names.filter(|(_, name)| !name.is_empty()).collect()
            }
            Err(_) => Vec::new(),
        }
    }

    /// Messages from before, which are no news.
    pub(crate) async fn keep_old(&self, messages: Vec<IncomingMessage>) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        let changed = store.apply(messages, None).await.map_err(internal)?;
        self.refresh_views(changed).await;
        Ok(())
    }

    /// Removes what is on this machine.
    pub(crate) async fn clear(&self, id: &ConversationId) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        store.clear(id).await.map_err(internal)?;
        self.refresh_views(vec![id.clone()]).await;
        Ok(())
    }

    /// After a change from here.
    async fn arrange(&self, news: Arrangement) -> Result<(), ErrorCode> {
        let mut arranged = self.arranged.lock().await;
        *arranged += 1;
        self.write_arrangement(news).await
    }

    /// Takes what the server says, unless something was changed from here while it was asked: then
    /// the answer may be older than the change, and it is asked again.
    async fn arrange_unless_changed(&self, news: Arrangement, before: u64) {
        let arranged = self.arranged.lock().await;
        if *arranged == before {
            let _ = self.write_arrangement(news).await;
        } else {
            self.rearranged.notify_one();
        }
    }

    async fn write_arrangement(&self, news: Arrangement) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        store.arrange(news).await.map_err(internal)?;
        self.reload().await;
        Ok(())
    }

    /// Reads the names again and announces them if they are different.
    async fn reload_contacts(&self) {
        let Some(store) = self.store() else { return };
        let _guard = self.reloading.lock().await;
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

    /// A number that this account has not used yet.
    pub(crate) fn next_number(&self) -> u64 {
        self.client_ids.next()
    }

    pub(crate) fn store(&self) -> Option<Store> {
        self.lock().store.clone()
    }

    pub(crate) fn set_name(&self, name: &str) {
        self.lock().name = name.into();
    }

    /// How we look, kept for the next start.
    pub(crate) async fn set_avatar(&self, avatar: &str) {
        let before = std::mem::replace(&mut self.lock().avatar, avatar.into());
        if before == avatar {
            return;
        }
        self.changes.mark(Change::Accounts);
        if let Some(store) = self.store() {
            // If this fails, it is learned again the next time.
            let _ = store.set_own_avatar(avatar).await;
        }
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
        let _ = store.expire(now_ms()).await;
        let avatar = store.own_avatar().await.unwrap_or_default();
        {
            let mut state = self.lock();
            state.avatar = avatar;
            state.store = Some(store);
        }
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
        let (texts, waiting_texts) = mpsc::unbounded_channel();
        let (files, waiting_files) = mpsc::unbounded_channel();
        let lines = Lines { texts, files };
        let me = Me {
            uid: session.remote_uid.clone(),
            name: session.display_name.clone(),
        };
        // What is typed appears at once, even if connecting takes long.
        tokio::join!(
            self.accept(orders, lines, store, &me),
            self.keep_ending(store),
            self.keep_appointments(store),
            self.connect(
                session,
                stored,
                store,
                (waiting_texts, waiting_files),
                running
            ),
        );
    }

    async fn connect(
        self: &Arc<Self>,
        mut session: AuthorizedSession,
        stored: bool,
        store: &Store,
        (texts, files): (UnboundedReceiver<Delivery>, UnboundedReceiver<Delivery>),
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
        let outbox = self.history.outbox.clone();
        let secrets = Secrets::new(store.clone(), outbox, &session.remote_uid);
        *lock(&self.secrets) = Some(secrets.clone());
        self.look_who_is_sealed(store).await;
        let link = realtime::run(
            self.http.clone(),
            session.clone(),
            store.clone(),
            events,
            running.cancel.child_token(),
            Settings {
                outbox: self.history.outbox.clone(),
                secrets: Some(secrets),
                ..Settings::default()
            },
        );
        tokio::join!(
            link,
            self.follow(news),
            self.keep_arranged(&session, &running.cancel),
            self.keep_acquainted(&session, store, &running.cancel),
            self.look_at_strangers(&session, store, &running.cancel),
            self.look_at_ourselves(&session, &running.cancel),
            self.fill(&session, store),
            self.deliver(texts, &session, store),
            self.deliver_files(files, &session, store),
        );
    }

    /// Leaves nothing half done: what was not sent says so, and what was typed too late to be
    /// kept goes back to the person.
    async fn wind_down(&self, store: &Store, orders: &mut UnboundedReceiver<Outgoing>) {
        self.lock().session = None;
        orders.close();
        while let Ok(order) = orders.try_recv() {
            let (Outgoing::New { request, .. } | Outgoing::Retry { request, .. }) = order;
            if let Some(request) = request {
                self.view.answer(request, Err(ErrorCode::SessionExpired));
            }
        }
        self.interrupt(store).await;
        self.refresh_shown().await;
    }

    async fn interrupt(&self, store: &Store) {
        let in_flight = self.in_flight.iter().map(|id| id.swap(0, Ordering::SeqCst));
        let in_flight = in_flight.filter(|id| *id != 0).collect();
        let _ = store.interrupt_sends(in_flight).await;
        self.transfers().clear();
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
    async fn follow(self: &Arc<Self>, mut news: mpsc::Receiver<RealtimeEvent>) {
        let mut was_online = false;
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
                        self.set_status(AccountStatus::Online);
                        self.linked.notify_one();
                        // Nobody told us what was rearranged elsewhere while we were away. The first
                        // time everything is asked for anyway.
                        if std::mem::replace(&mut was_online, true) {
                            self.rearranged.notify_one();
                        }
                    }
                    RealtimeEvent::Link(LinkState::Offline { .. }) => {
                        self.set_status(AccountStatus::Offline)
                    }
                    RealtimeEvent::Link(LinkState::Expired) => self.expire(),
                    RealtimeEvent::Stored(conversations) => changed.extend(conversations),
                    RealtimeEvent::Pictures(addresses) => {
                        if let Some(media) = self.media().filter(|_| self.gates.is_ahead(&self.id))
                        {
                            media.fetch_ahead(addresses);
                        }
                    }
                    RealtimeEvent::Reminders => {
                        self.changes.mark(Change::Reminders(self.id));
                    }
                    RealtimeEvent::Heard(words) => self.heard.send_modify(|heard| {
                        if heard.len() >= 20 {
                            heard.remove(0);
                        }
                        heard.push(words);
                    }),
                    RealtimeEvent::Phone(news) => self.history.hear(news),
                    RealtimeEvent::Sealed => {
                        if let Some(store) = self.store() {
                            self.look_who_is_sealed(&store).await;
                        }
                    }
                    RealtimeEvent::Call(news) => self.calls.hear(self, news),
                    RealtimeEvent::Acquainted => self.acquainted.notify_one(),
                    RealtimeEvent::Officials { ids, refused } => {
                        let count = ids.len();
                        log::info!("told of official accounts: {count}, blocked: {refused}");
                        let _ = self.refuse_officials(&ids, refused).await;
                    }
                    RealtimeEvent::Rearranged => self.rearranged.notify_one(),
                    RealtimeEvent::Lifetimes(told) => {
                        if told.iter().any(|(id, ms)| *ms != self.lifetime_in(id)) {
                            self.rearranged.notify_one();
                        }
                    }
                    RealtimeEvent::Typing(places) => {
                        for (place, person) in places {
                            self.changes.mark(Change::Typing(self.id, place, person));
                        }
                    }
                    RealtimeEvent::FileReady(file) => self.ready.send_modify(|ready| {
                        // Those of other devices are never asked for.
                        if ready.len() >= 50 {
                            ready.remove(0);
                        }
                        ready.push(file);
                    }),
                }
                next = news.try_recv().ok();
            }
            if !changed.is_empty() {
                self.refresh_views(changed).await;
            }
        }
    }

    /// Asks how things are arranged whenever that has changed, many changes at once.
    async fn keep_arranged(&self, session: &AuthorizedSession, cancel: &CancellationToken) {
        let next = async || {
            self.rearranged.notified().await;
            tokio::time::sleep(Duration::from_millis(150)).await;
        };
        while cancel.run_until_cancelled(next()).await.is_some() {
            let before = *self.arranged.lock().await;
            let arrangement = fetch_arrangement(&self.http, session).await;
            self.arrange_unless_changed(arrangement, before).await;
        }
    }

    /// Again with each connection, until there was one that worked.
    async fn fill(&self, session: &AuthorizedSession, store: &Store) {
        while !self.fill_once(session, store).await {
            self.linked.notified().await;
        }
    }

    /// Names and latest messages, for an account that is new here or was away for long. Whether there is no reason to
    /// ask again.
    async fn fill_once(&self, session: &AuthorizedSession, store: &Store) -> bool {
        let before = *self.arranged.lock().await;
        let (names, messages, arrangement) = tokio::join!(
            fetch_directory(&self.http, session),
            preload(&self.http, session),
            fetch_arrangement(&self.http, session)
        );
        if [names.as_ref().err(), messages.as_ref().err()]
            .contains(&Some(&ErrorCode::SessionExpired))
        {
            self.expire();
            return true;
        }
        let is_whole = names.is_ok() && messages.is_ok();
        // Either may be missing: the live connection brings the messages, and senders have names.
        if let Ok(names) = names {
            self.keep_directory(store, names).await;
        }
        let changed = match messages {
            Ok(messages) => store.apply(messages, None).await.unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        self.arrange_unless_changed(arrangement, before).await;
        self.refresh_views(changed).await;
        self.lock().filled = true;
        self.met.notify_one();
        self.changes.mark(Change::Accounts);
        is_whole
    }

    /// The picture may have been changed on the phone. And the name may be missing: not every answer to signing in has it.
    async fn look_at_ourselves(&self, session: &AuthorizedSession, cancel: &CancellationToken) {
        let me = im_contacts::me(&self.http, session);
        if let Some(Ok(me)) = cancel.run_until_cancelled(me).await {
            let name = if me.own_name.is_empty() {
                &me.name
            } else {
                &me.own_name
            };
            if !name.is_empty() && self.info().display_name != *name {
                self.set_name(name);
                self.changes.mark(Change::Accounts);
            }
            self.set_avatar(&me.avatar).await;
        }
    }

    /// Asks how those look who are in no list, everybody once.
    async fn look_at_strangers(
        &self,
        session: &AuthorizedSession,
        store: &Store,
        cancel: &CancellationToken,
    ) {
        let mut asked = HashSet::from([session.remote_uid.clone()]);
        let mut turned = self.view.turned();
        let look = async {
            loop {
                tokio::select! {
                    () = self.met.notified() => {}
                    changed = turned.changed() => if changed.is_err() { return },
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
                if !self.lock().filled {
                    continue; // Friends are not known yet.
                }
                let mut people = store.strangers().await.unwrap_or_default();
                let shown = self.view.faceless(self.id);
                let (place, writers) = shown.unzip();
                people.extend(writers.into_iter().flatten());
                people.retain(|id| asked.insert(id.clone()));
                if people.is_empty() {
                    continue;
                }
                let (found, unasked) = im_contacts::strangers(&self.http, session, &people).await;
                // They have their turn again, once there is a connection.
                asked.retain(|id| !unasked.contains(id));
                if found.is_empty() {
                    continue;
                }
                let faces = found.into_iter().map(|person| Contact {
                    id: ConversationId {
                        kind: ConversationKind::Direct,
                        remote_id: person.id,
                    },
                    name: person.name,
                    avatar: person.avatar,
                });
                if store.show_faces(faces.collect()).await.is_ok() {
                    self.refresh_views(place.into_iter().collect()).await;
                }
            }
        };
        cancel.run_until_cancelled(look).await;
    }

    async fn keep_directory(&self, store: &Store, directory: Directory) {
        for (kind, list) in [
            (ConversationKind::Direct, directory.friends),
            (ConversationKind::Group, directory.groups),
        ] {
            if let Some(list) = list {
                let _ = store.set_listed(kind, list).await;
            }
        }
        self.reload_contacts().await;
        self.reload().await;
    }

    /// Asks for the friends and groups whenever something about them has changed, many changes at
    /// once.
    async fn keep_acquainted(
        &self,
        session: &AuthorizedSession,
        store: &Store,
        cancel: &CancellationToken,
    ) {
        let next = async || {
            self.acquainted.notified().await;
            tokio::time::sleep(Duration::from_millis(150)).await;
        };
        while cancel.run_until_cancelled(next()).await.is_some() {
            match fetch_directory(&self.http, session).await {
                Ok(directory) => self.keep_directory(store, directory).await,
                Err(ErrorCode::SessionExpired) => return self.expire(),
                Err(_) => {}
            }
            // Requests are asked for by whoever shows them.
            self.changes.mark(Change::Contacts(self.id));
        }
    }

    /// Puts messages into their conversations at once, in the order they were typed.
    async fn accept(
        &self,
        orders: &mut UnboundedReceiver<Outgoing>,
        lines: Lines,
        store: &Store,
        me: &Me,
    ) {
        while let Some(order) = orders.recv().await {
            let client_id = self.client_ids.next();
            let (request, message, with_files) = match order {
                Outgoing::New {
                    request,
                    to,
                    mut content,
                    reply_to,
                    with_files,
                } => {
                    if let Some(original) = reply_to {
                        content.quote = quote(store, &to, original, me).await;
                        if content.quote.is_none() {
                            if let Some(request) = request {
                                self.view.answer(request, Err(ErrorCode::NotFound));
                            }
                            continue;
                        }
                    }
                    let now_ms = i64::try_from(client_id).unwrap_or(i64::MAX);
                    let inserted = store
                        .insert_outgoing(&to, client_id, &content, now_ms)
                        .await;
                    let message = inserted.map(|local_id| Some((local_id, to, *content)));
                    (request, message, with_files)
                }
                Outgoing::Retry { request, local_id } => {
                    let found = store.retry(local_id, client_id).await;
                    let message =
                        found.map(|found| found.map(|(to, content)| (local_id, to, content)));
                    (request, message, false)
                }
            };
            let result = match message {
                Ok(Some((local_id, to, content))) => {
                    let has_file = unsent(&content).is_some();
                    if has_file {
                        let all = content.attachment.as_ref().map_or(0, |file| file.size);
                        let cancel = CancellationToken::new();
                        let transfer = Transfer {
                            cancel,
                            done: 0,
                            all,
                        };
                        self.transfers().insert(local_id, transfer);
                    }
                    self.refresh_views(vec![to.clone()]).await;
                    let line = if has_file || with_files {
                        &lines.files
                    } else {
                        &lines.texts
                    };
                    let _ = line.send(Delivery {
                        local_id,
                        to,
                        client_id,
                        content,
                    });
                    Ok(())
                }
                Ok(None) => Err(ErrorCode::NotFound),
                Err(_) => Err(ErrorCode::Internal),
            };
            if let Some(request) = request {
                self.view.answer(request, result);
            }
        }
    }

    /// One after the other, so that they arrive in order.
    async fn deliver(
        &self,
        mut waiting: UnboundedReceiver<Delivery>,
        session: &AuthorizedSession,
        store: &Store,
    ) {
        while let Some(delivery) = waiting.recv().await {
            self.send_out(&delivery, None, &self.in_flight[0], session, store)
                .await;
        }
    }

    async fn deliver_files(
        &self,
        mut waiting: UnboundedReceiver<Delivery>,
        session: &AuthorizedSession,
        store: &Store,
    ) {
        while let Some(delivery) = waiting.recv().await {
            let Some(unsent) = unsent(&delivery.content) else {
                self.send_out(&delivery, None, &self.in_flight[1], session, store)
                    .await;
                continue;
            };
            let local_id = delivery.local_id;
            let cancel = self.transfers().get(&local_id).map(|t| t.cancel.clone());
            let cancel = cancel.unwrap_or_default();
            let uploading = self.upload(&delivery, unsent, session);
            let uploaded = cancel.run_until_cancelled(uploading).await;
            self.transfers().remove(&local_id);
            match uploaded {
                Some(Ok(upload)) => {
                    self.send_out(&delivery, Some(&upload), &self.in_flight[1], session, store)
                        .await;
                }
                // Nobody has received anything yet, so this is a certain failure.
                failed => {
                    let failed_state = MessageState::Failed;
                    let _ = store
                        .set_outgoing_state(delivery.client_id, failed_state, None)
                        .await;
                    self.refresh_views(vec![delivery.to]).await;
                    if let Some(Err(ErrorCode::SessionExpired)) = failed {
                        self.expire();
                    }
                }
            }
        }
    }

    async fn upload(
        &self,
        delivery: &Delivery,
        unsent: Unsent,
        session: &AuthorizedSession,
    ) -> Result<Upload, ErrorCode> {
        let is_sealed = self.is_sealed(&delivery.to);
        let (path, first) = match unsent {
            Unsent::File(path) => (path, None),
            Unsent::Film(path, first) => (path, Some(first)),
            Unsent::Contact(id) => {
                let url = code_of(&self.http, session, &id).await?;
                return Ok(Upload {
                    id,
                    url,
                    ..Upload::default()
                });
            }
            Unsent::Recording(address) => {
                return self
                    .upload_recording(delivery, address, is_sealed, session)
                    .await;
            }
        };
        let look = spawn_blocking(move || LocalFile::look(&path)).await;
        let file = look.map_err(|_| ErrorCode::Internal)??;
        if (delivery.content.kind == MessageKind::Photo) != file.picture.is_some() {
            return Err(ErrorCode::NotFound); // It is another file by now.
        }
        let progress = |done| {
            if let Some(transfer) = self.transfers().get_mut(&delivery.local_id) {
                transfer.done = done;
                transfer.all = file.size;
            }
            self.changes.mark(Change::Sending(self.id));
        };
        if is_sealed {
            return self
                .upload_sealed(delivery, &file, first, session, progress)
                .await;
        }
        let to = &delivery.to;
        let thumb = match first {
            Some(first) => {
                let media = self.media().ok_or(ErrorCode::Unavailable)?;
                let jpeg = media.bytes(first).await?;
                let number = self.client_ids.next();
                let first =
                    im_media::upload_picture(&self.http, session, to, number, jpeg, false).await?;
                Some(first.url)
            }
            None => None,
        };
        let mut upload = im_media::upload(
            &self.http,
            session,
            to,
            delivery.client_id,
            &file,
            None,
            progress,
        )
        .await?;
        if upload.url.is_empty() {
            upload.url = self.address_of(&upload.id).await?.url;
        }
        if let Some(thumb) = thumb {
            upload.thumb = thumb;
        }
        Ok(upload)
    }

    /// The service gets nothing that it could read. Each part has a key of its own, which stands behind its address.
    async fn upload_sealed(
        &self,
        delivery: &Delivery,
        file: &LocalFile,
        first: Option<String>,
        session: &AuthorizedSession,
        progress: impl FnMut(u64) + Send,
    ) -> Result<Upload, ErrorCode> {
        /// Of the small picture that stands there until the whole one is fetched.
        const SMALL: u32 = 480;
        // It is sealed and opened as a whole.
        if file.size > FILM_LIMIT as u64 {
            return Err(ErrorCode::Rejected);
        }
        let (to, path, is_picture) = (&delivery.to, file.path.clone(), file.picture.is_some());
        let sealed = spawn_blocking(move || {
            let mut bytes = std::fs::read(path).map_err(|_| ErrorCode::NotFound)?;
            let checksum = im_media::checksum(&bytes);
            let small = if is_picture {
                let frame = Frame {
                    width: SMALL,
                    height: SMALL,
                    ..Frame::default()
                };
                let small = decode(&bytes, frame).and_then(|picture| to_jpeg(picture, SMALL));
                Some(small.map_err(|_| ErrorCode::Rejected)?)
            } else {
                None
            };
            let key = seal_file(&mut bytes).map_err(|_| ErrorCode::Internal)?;
            Ok::<_, ErrorCode>((bytes, key, checksum, small))
        });
        let (bytes, key, checksum, small) = sealed.await.map_err(|_| ErrorCode::Internal)??;
        if bytes.len() as u64 != file.size {
            return Err(ErrorCode::NotFound); // It is another file by now.
        }
        let small = match first {
            Some(first) => {
                let media = self.media().ok_or(ErrorCode::Unavailable)?;
                Some(media.bytes(first).await?)
            }
            None => small,
        };
        let thumb = match small {
            Some(mut small) => {
                let key = seal_file(&mut small).map_err(|_| ErrorCode::Internal)?;
                let number = self.client_ids.next();
                let small =
                    im_media::upload_picture(&self.http, session, to, number, small, true).await?;
                put_together(&small.url, &key)
            }
            None => String::new(),
        };
        // Its name says a lot. Whoever gets it finds the right one among what is sealed.
        let ending = file
            .name
            .rsplit_once('.')
            .map_or("bin", |(_, ending)| ending);
        let nameless = LocalFile {
            name: format!("{}.{ending}", delivery.client_id),
            ..file.clone()
        };
        let sealed = Some(bytes.into());
        let sent = im_media::upload(
            &self.http,
            session,
            to,
            delivery.client_id,
            &nameless,
            sealed,
            progress,
        );
        let mut upload = sent.await?;
        if upload.url.is_empty() {
            upload.url = self.address_of(&upload.id).await?.url;
        }
        if upload.best.is_empty() {
            upload.best.clone_from(&upload.url);
        }
        Ok(Upload {
            url: put_together(&upload.url, &key),
            best: put_together(&upload.best, &key),
            thumb,
            checksum,
            ..upload
        })
    }

    async fn upload_recording(
        &self,
        delivery: &Delivery,
        address: String,
        is_sealed: bool,
        session: &AuthorizedSession,
    ) -> Result<Upload, ErrorCode> {
        let media = self.media().ok_or(ErrorCode::Unavailable)?;
        let mut bytes = media.bytes(address).await?;
        let duration = delivery
            .content
            .attachment
            .as_ref()
            .map_or(0, |voice| voice.duration_ms);
        let key = is_sealed.then(|| seal_file(&mut bytes)).transpose();
        let key = key.map_err(|_| ErrorCode::Internal)?;
        let (to, client_id) = (&delivery.to, delivery.client_id);
        let sent = im_media::upload_voice(
            &self.http, session, to, client_id, bytes, duration, is_sealed,
        );
        let mut upload = sent.await?;
        if upload.best.is_empty() {
            let ready = self.address_of(&upload.id).await?;
            (upload.url, upload.best) = (ready.url, ready.best);
        }
        if upload.url.is_empty() {
            upload.url.clone_from(&upload.best);
        }
        if let Some(key) = key {
            // Nothing can be made of it there, so whatever there is, is the same.
            upload.best = put_together(&upload.best, &key);
            upload.url = put_together(&upload.url, &key);
        }
        Ok(upload)
    }

    /// What somebody else is to get of a message, or `None` if it cannot be passed on.
    pub(crate) async fn to_pass_on(&self, local_id: i64) -> Result<Content, ErrorCode> {
        let (_, _, row) = self.message(local_id).await?;
        if row.recalled {
            return Err(ErrorCode::Rejected);
        }
        let text = |body: String| Content {
            body,
            ..Content::default()
        };
        let Some(mut file) = row.attachment else {
            let is_text = row.kind == MessageKind::Text && !row.body.trim().is_empty();
            let styles = row.styles;
            let content = is_text.then(|| Content {
                styles,
                ..text(row.body)
            });
            return content.ok_or(ErrorCode::Rejected);
        };
        (file.album, file.album_place, file.album_count) = Default::default();
        let is_served = file.url.starts_with("http");
        match row.kind {
            MessageKind::Link if row.body.contains(&file.url) => Ok(text(row.body)),
            MessageKind::Link => Ok(text(
                format!("{}\n{}", row.body, file.url).trim().to_owned(),
            )),
            MessageKind::File if file.checksum.is_empty() => Err(ErrorCode::Rejected),
            MessageKind::Photo
            | MessageKind::Video
            | MessageKind::File
            | MessageKind::Voice
            | MessageKind::Sticker
            | MessageKind::Gif
            | MessageKind::Contact
                if is_served =>
            {
                // The words of a recording are only ours.
                let words = row.kind != MessageKind::Voice;
                Ok(Content {
                    kind: row.kind,
                    body: if words { row.body } else { String::new() },
                    attachment: Some(file),
                    ..Content::default()
                })
            }
            _ => Err(ErrorCode::Rejected),
        }
    }

    /// The text of a message in another language. What only two people can read is not shown to the service.
    pub(crate) async fn translate(
        &self,
        local_id: i64,
        part: &str,
        into: &str,
    ) -> Result<String, ErrorCode> {
        let session = self.session()?;
        let (_, conversation, row) = self.message(local_id).await?;
        let is_text = matches!(row.kind, MessageKind::Text | MessageKind::Link);
        if !is_text || row.recalled || self.secrets_with(&conversation).is_some() {
            return Err(ErrorCode::Rejected);
        }
        let words = if part.is_empty() { &row.body } else { part };
        let request = self.client_ids.next();
        im_chat::translate(&self.http, &session, &conversation, request, words, into).await
    }

    /// Asks what was said in a voice message and keeps it with the message.
    pub(crate) async fn read_voice(&self, local_id: i64) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let (store, conversation, row) = self.message(local_id).await?;
        let recording = row
            .attachment
            .filter(|_| row.kind == MessageKind::Voice)
            // The service would need the key.
            .filter(|voice| take_apart(&voice.url).is_none())
            .ok_or(ErrorCode::Rejected)?;
        // The answer may be faster than the server's receipt for the question.
        let mut heard = self.heard.subscribe();
        let request = im_chat::ask_what_was_said(&self.http, &session, &recording.url).await?;
        let is_it = |words: &Heard| words.request == request;
        let found = heard.wait_for(|heard| heard.iter().any(is_it));
        let found = timeout(HEARD_WITHIN, found).await;
        let found = found.map_err(|_| ErrorCode::Timeout)?;
        let words = {
            let heard = found.map_err(|_| ErrorCode::Internal)?;
            let words = heard.iter().find(|words| is_it(words));
            words.and_then(|words| words.text.clone())
        };
        let words = words.ok_or(ErrorCode::Rejected)?;
        if words.is_empty() {
            return Err(ErrorCode::NotFound);
        }
        store.set_words(local_id, words).await.map_err(internal)?;
        self.refresh_views(vec![conversation]).await;
        Ok(())
    }

    /// Waits until the server has told where an uploaded file is. It may have done so already.
    async fn address_of(&self, file_id: &str) -> Result<ReadyFile, ErrorCode> {
        let mut ready = self.ready.subscribe();
        let is_it = |file: &ReadyFile| file.file_id == file_id;
        let found = ready.wait_for(|ready| ready.iter().any(is_it));
        let found = timeout(READY_WITHIN, found).await;
        let found = found.map_err(|_| ErrorCode::Timeout)?;
        let ready = found.map_err(|_| ErrorCode::Internal)?;
        let file = ready.iter().find(|file| is_it(file));
        file.cloned().ok_or(ErrorCode::Internal)
    }

    async fn send_out(
        &self,
        delivery: &Delivery,
        upload: Option<&Upload>,
        in_flight: &AtomicU64,
        session: &AuthorizedSession,
        store: &Store,
    ) {
        let Delivery {
            local_id,
            to,
            client_id,
            content,
        } = delivery;
        in_flight.store(*client_id, Ordering::SeqCst);
        let quoted = match &content.quote {
            Some(quote) => store.find(to, &quote.server_id).await.ok().flatten(),
            None => None,
        };
        let message = im_chat::Outgoing {
            to,
            client_id: *client_id,
            content,
            quoted: quoted.as_ref(),
            upload,
            lifetime_ms: self.lifetime_in(to),
        };
        let outcome = match self.secrets_with(to) {
            Some(secrets) => self.send_sealed(&secrets, session, &message).await,
            None => send(&self.http, session, &message).await,
        };
        let (state, server_id) = match &outcome {
            SendOutcome::Accepted { server_id } => (MessageState::Sent, server_id.as_deref()),
            SendOutcome::Rejected(_) => (MessageState::Failed, None),
            SendOutcome::Uncertain => (MessageState::Uncertain, None),
        };
        let upload = upload.filter(|_| content.kind != MessageKind::Contact);
        if let (MessageState::Sent, Some(upload), Some(file)) = (state, upload, &content.attachment)
        {
            // The file on this machine may go away, the one at the server stays.
            let has_best = !upload.best.is_empty();
            let served = Attachment {
                url: if has_best { &upload.best } else { &upload.url }.clone(),
                thumb: if has_best && content.kind == MessageKind::Photo {
                    upload.url.clone()
                } else if content.kind == MessageKind::Video {
                    upload.thumb.clone()
                } else {
                    String::new()
                },
                checksum: upload.checksum.clone(),
                ..file.clone()
            };
            let _ = store.set_attachment(*local_id, served).await;
        }
        let _ = store.set_outgoing_state(*client_id, state, server_id).await;
        in_flight.store(0, Ordering::SeqCst);
        self.refresh_views(vec![to.clone()]).await;
        if outcome == SendOutcome::Rejected(ErrorCode::SessionExpired) {
            self.expire();
        }
    }

    /// Whatever cannot be sealed is not sent at all, because nobody expects it to go in the open.
    async fn send_sealed(
        &self,
        secrets: &Secrets,
        session: &AuthorizedSession,
        message: &im_chat::Outgoing<'_>,
    ) -> SendOutcome {
        let person = &message.to.remote_id;
        let parcel = Parcel::pack(&self.http, session, message);
        let parcel = match parcel.await {
            Ok(Some(parcel)) => parcel,
            Ok(None) => return SendOutcome::Rejected(ErrorCode::Unavailable),
            Err(error) => return SendOutcome::Rejected(error),
        };
        let sealed = match secrets.seal(person, &parcel).await {
            Ok(sealed) => sealed,
            Err(error) => return SendOutcome::Rejected(error),
        };
        let registration = secrets.registration().await;
        im_chat::encrypted::send_sealed(
            &self.http,
            session,
            person,
            message.client_id,
            registration,
            &parcel,
            &sealed,
        )
        .await
    }

    fn secrets_with(&self, to: &ConversationId) -> Option<Secrets> {
        self.is_sealed(to)
            .then(|| lock(&self.secrets).clone())
            .flatten()
    }

    /// Whether only the devices of both people can read what is written there.
    pub(crate) fn is_sealed(&self, id: &ConversationId) -> bool {
        id.kind == ConversationKind::Direct && lock(&self.sealed).contains(&id.remote_id)
    }

    /// Whether the keys of the other person are not what they were.
    pub(crate) fn is_doubted(&self, id: &ConversationId) -> bool {
        self.is_sealed(id) && lock(&self.doubted).contains(&id.remote_id)
    }

    /// What both people can compare. `NotFound` if nothing is encrypted there.
    pub(crate) async fn safety_code(&self, id: &ConversationId) -> Result<String, ErrorCode> {
        let secrets = self.secrets_with(id).ok_or(ErrorCode::NotFound)?;
        secrets.code_with(&id.remote_id).await
    }

    pub(crate) async fn trust(&self, id: &ConversationId) -> Result<(), ErrorCode> {
        let secrets = self.secrets_with(id).ok_or(ErrorCode::NotFound)?;
        secrets.trust(&id.remote_id).await?;
        let store = self.store().ok_or(ErrorCode::Internal)?;
        self.look_who_is_sealed(&store).await;
        Ok(())
    }

    async fn look_who_is_sealed(&self, store: &Store) {
        let secrets = lock(&self.secrets).clone();
        let doubted = match secrets {
            Some(secrets) => secrets.doubted().await,
            None => HashSet::new(),
        };
        let others = std::mem::replace(&mut *lock(&self.doubted), doubted.clone()) != doubted;
        let people = store.secret_people().await.unwrap_or_default();
        let people = HashSet::from_iter(people);
        let before = std::mem::replace(&mut *lock(&self.sealed), people.clone());
        if others || before != people {
            self.changes.mark(Change::Conversations(self.id));
        }
    }

    /// From now on, what is written there is encrypted. Tells the service our keys, if it has none.
    pub(crate) async fn seal(&self, id: &ConversationId) -> Result<(), ErrorCode> {
        if id.kind != ConversationKind::Direct {
            return Err(ErrorCode::Unavailable);
        }
        let secrets = lock(&self.secrets).clone();
        let secrets = secrets.ok_or(ErrorCode::Unavailable)?;
        secrets.begin_with(&id.remote_id).await?;
        let store = self.store().ok_or(ErrorCode::Internal)?;
        self.look_who_is_sealed(&store).await;
        Ok(())
    }

    fn lifetime_in(&self, id: &ConversationId) -> i64 {
        let conversations = self.conversations();
        let summary = conversations.iter().find(|c| c.id == *id);
        summary.map_or(0, |c| c.lifetime_ms)
    }

    /// How far the file of a message has got, or `None` if it is not on its way.
    pub(crate) fn sending_progress(&self, local_id: i64) -> Option<(u64, u64)> {
        let transfers = self.transfers();
        transfers.get(&local_id).map(|t| (t.done, t.all))
    }

    /// Stops an upload. The message stays and can be sent again.
    pub(crate) fn cancel_sending(&self, local_id: i64) {
        if let Some(transfer) = self.transfers().get(&local_id) {
            transfer.cancel.cancel();
        }
    }

    fn transfers(&self) -> MutexGuard<'_, HashMap<i64, Transfer>> {
        self.transfers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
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
        self.calls.end_for(Some(self.id)).await;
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

    pub(crate) fn session(&self) -> Result<Arc<AuthorizedSession>, ErrorCode> {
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

    /// How a pin names one of the messages in this conversation.
    pub(crate) async fn quote(&self, of: &ConversationId, local_id: i64) -> Option<Quote> {
        let (store, session) = (self.store()?, self.session().ok()?);
        let me = Me {
            uid: session.remote_uid.clone(),
            name: session.display_name.clone(),
        };
        quote(&store, of, local_id, &me).await
    }

    /// Reacts with an icon, or takes back all reactions if it is empty.
    pub(crate) async fn react(&self, local_id: i64, icon: String) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let (store, conversation, row) = self.message(local_id).await?;
        let server_id = row.id_at_server().ok_or(ErrorCode::Rejected)?;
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
    /// Those of one conversation go with one request. What cannot be taken back does not keep the others from it.
    pub(crate) async fn recall(&self, local_ids: &[i64]) -> Result<(), ErrorCode> {
        /// We were never told how many the service takes.
        const TOGETHER: usize = 50;
        self.session()?;
        let mut result = Ok(());
        let mut places: Vec<(ConversationId, Vec<Ours>)> = Vec::new();
        for &local_id in local_ids {
            let (conversation, row) = match self.message(local_id).await {
                Ok((_, conversation, row)) => (conversation, row),
                Err(error) => {
                    result = result.and(Err(error));
                    continue;
                }
            };
            let (true, Some(server_id), Some(client_id)) =
                (row.outgoing, row.id_at_server(), row.client_id)
            else {
                result = result.and(Err(ErrorCode::Rejected));
                continue;
            };
            let message = (local_id, server_id, client_id);
            match places.iter_mut().find(|(place, _)| *place == conversation) {
                Some((_, messages)) => messages.push(message),
                None => places.push((conversation, vec![message])),
            }
        }
        for (conversation, messages) in places {
            for some in messages.chunks(TOGETHER) {
                result = result.and(self.recall_from(&conversation, some).await);
            }
        }
        result
    }

    async fn recall_from(
        &self,
        conversation: &ConversationId,
        messages: &[Ours],
    ) -> Result<(), ErrorCode> {
        let session = self.session()?;
        let store = self.store().ok_or(ErrorCode::Internal)?;
        let is_sealed = self.is_sealed(conversation);
        let gone = if let [(_, server_id, client_id)] = messages {
            let number = self.client_ids.next();
            im_chat::recall(
                &self.http,
                &session,
                conversation,
                number,
                server_id,
                *client_id,
                is_sealed,
            )
            .await?;
            vec![true]
        } else {
            let list: Vec<_> = messages
                .iter()
                .map(|(_, server_id, client_id)| Recalled {
                    request_id: self.client_ids.next(),
                    server_id,
                    client_id: *client_id,
                })
                .collect();
            im_chat::recall_all(&self.http, &session, conversation, &list, is_sealed).await?
        };
        for ((local_id, ..), _) in messages.iter().zip(&gone).filter(|(_, gone)| **gone) {
            store.mark_recalled(*local_id).await.map_err(internal)?;
        }
        self.refresh_views(vec![conversation.clone()]).await;
        if gone.contains(&false) {
            return Err(ErrorCode::Rejected);
        }
        Ok(())
    }

    /// Removes a message from this account, but not from others.
    pub(crate) async fn hide(&self, local_id: i64) -> Result<(), ErrorCode> {
        let (store, conversation, row) = self.message(local_id).await?;
        if row.state == MessageState::Sending {
            return Err(ErrorCode::Rejected);
        }
        // What never reached the server is only here.
        if let Some(server_id) = row.id_at_server() {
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

    /// Takes back that a message was removed, on this computer. The service cannot do it.
    pub(crate) async fn bring_back(&self, local_id: i64) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Unavailable)?;
        let changed = store.bring_back(local_id).await.map_err(internal)?;
        self.refresh_views(vec![changed.ok_or(ErrorCode::NotFound)?])
            .await;
        Ok(())
    }

    pub(crate) async fn close_store(&self) {
        let store = self.lock().store.take();
        if let Some(store) = store {
            let _ = store.close().await;
        }
    }

    /// `tell` lets the others know that we have seen their messages.
    /// `until` is the last message that the person has seen, or none for all.
    pub(crate) async fn mark_read(
        &self,
        id: &ConversationId,
        until: Option<i64>,
        tell: bool,
    ) -> Result<(), ErrorCode> {
        let store = self.store().ok_or(ErrorCode::Internal)?;
        let is_marked = self.conversations().iter().any(|c| c.id == *id && c.marked);
        store.mark_read(id, until).await.map_err(internal)?;
        self.reload().await;
        if is_marked {
            // If it fails, the mark comes back with the next connection.
            let _ = self.set_marked(id, false).await;
        }
        if tell {
            self.tell_seen(&store, id, until).await;
        }
        Ok(())
    }

    /// Failing does no harm: the next message brings another chance.
    async fn tell_seen(&self, store: &Store, id: &ConversationId, until: Option<i64>) {
        let Ok(session) = self.session() else { return };
        let Ok(Some(latest)) = store.latest_incoming(id, until).await else {
            return;
        };
        let Some(server_id) = latest.id_at_server() else {
            return;
        };
        let told = || self.told.lock().unwrap_or_else(PoisonError::into_inner);
        if told().insert(id.clone(), server_id.clone()) == Some(server_id) {
            return;
        }
        if im_chat::tell_seen(&self.http, &session, id, &latest)
            .await
            .is_err()
        {
            told().remove(id);
        }
    }

    pub(crate) async fn tell_typing(&self, id: &ConversationId) -> Result<(), ErrorCode> {
        im_chat::tell_typing(&self.http, &*self.session()?, id).await
    }

    /// Brings the open window up to date after sends were interrupted.
    pub(crate) async fn refresh_shown(&self) {
        let all = self.conversations().iter().map(|c| c.id.clone()).collect();
        self.refresh_views(all).await;
    }

    async fn refresh_views(&self, changed: Vec<ConversationId>) {
        self.reload().await;
        self.view.changed(self.id, changed);
        self.met.notify_one();
    }

    /// Reads the conversation list again and announces it if it is different.
    pub(crate) async fn reload(&self) {
        let Some(store) = self.store() else { return };
        let _guard = self.reloading.lock().await;
        let (Ok(list), Ok(labels), Ok(hidden_pin), Ok(two_boxes)) = (
            store.conversations().await,
            store.labels().await,
            store.hidden_pin().await,
            store.has_two_boxes().await,
        ) else {
            return;
        };
        self.ending.notify_one();
        let (changed, unread_changed) = {
            let mut state = self.lock();
            let old = std::mem::replace(&mut state.conversations, Arc::new(list));
            let relabelled = *state.labels != labels;
            state.labels = Arc::new(labels);
            state.hidden_pin = hidden_pin;
            let split = std::mem::replace(&mut state.two_boxes, two_boxes) != two_boxes;
            (
                relabelled || split || old != state.conversations,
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

/// What is only on this machine and has to be uploaded before the message is sent.
enum Unsent {
    File(PathBuf),
    /// With the address of its first picture in [`Media`].
    Film(PathBuf, String),
    /// Its address in [`Media`].
    Recording(String),
    /// The id of someone whose code has to be fetched.
    Contact(String),
}

fn unsent(content: &Content) -> Option<Unsent> {
    let attachment = content.attachment.as_ref()?;
    let address = &attachment.url;
    let url = Url::parse(address).ok()?;
    if content.kind == MessageKind::Contact {
        let id = url.fragment()?.strip_prefix("uid=")?;
        return Some(Unsent::Contact(id.to_owned()));
    }
    match url.scheme() {
        "file" if content.kind == MessageKind::Video => {
            let path = url.to_file_path().ok()?;
            Some(Unsent::Film(path, attachment.thumb.clone()))
        }
        "file" => url.to_file_path().ok().map(Unsent::File),
        RECORDING => Some(Unsent::Recording(address.clone())),
        _ => None,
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
    let server_id = row.id_at_server()?;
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
        server_id,
        client_id: row.client_id?.to_string(),
        sender_id,
        sender_name,
        text: row.body,
    })
}

/// Without those that the user has silenced or hidden.
fn unread(conversations: &[ConversationSummary]) -> u32 {
    let now = now_ms();
    conversations
        .iter()
        .filter(|c| c.muted_until_ms <= now && !c.hidden)
        .map(|c| c.unread)
        .fold(0, u32::saturating_add)
}

fn now_ms() -> i64 {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    i64::try_from(now.as_millis()).unwrap_or(i64::MAX)
}

/// Friends by their ids, under the names that we gave them.
fn own_names(contacts: &[Contact]) -> HashMap<&str, &String> {
    let people = contacts.iter().filter(|contact| {
        contact.id.kind == ConversationKind::Direct
            && contact.name != OWN_NOTES
            && !contact.name.is_empty()
    });
    let named = people.map(|contact| (&*contact.id.remote_id, &contact.name));
    named.collect()
}
