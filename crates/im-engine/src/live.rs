use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use im_auth::{
    AccountSettings, LoginState, Passcode, PhoneLogin, Vault, login_with_password, login_with_qr,
    new_identity, reset_password,
};
use im_chat::BankCard;
use im_codec::{DeviceKind, DeviceName, Film, FilmFacts, Output, Player, Recorder, Reel, Sound};
use im_contacts::{FriendAct, GroupAct, LabelChange, OwnChange, OwnPicture};
use im_media::{Frame, LocalFile, Picture};
use im_model::{
    AccountId, Attachment, BoardItem, Contact, Content, ConversationId, ConversationKind,
    ConversationSummary, ErrorCode, FriendRequests, Gif, GifTopic, GroupInfo, Invitation, Label,
    Later, LinkPreview, MessageKind, MessageRow, Person, Pin, PinKind, Poll, PollRules,
    QuickMessage, Reminder, Repeat, StickerId, StickerPack,
};
use im_ocr::Word;
use im_transport::AuthorizedSession;
use im_update::Release;
use sha2::{Digest, Sha256};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;
use tokio::task::spawn_blocking;
use tokio_util::sync::CancellationToken;
use url::Url;
use zeroize::Zeroizing;

use crate::account::{Account, AccountInfo, AccountStatus, Outgoing, Tools};
use crate::calls::{Calls, CoderSource, GroupToCall};
use crate::door::Door;
use crate::eyes::{self, Eyes};
use crate::media::{Gates, RECORDING, Show};
use crate::reel::Unwatched;
use crate::registry::Registry;
use crate::stickers::StickerChoice;
use crate::view::View;
use crate::{Change, ChangeSet, EngineConfig, LoginId, Paging, RequestId};

/// Whoever looks for something finds it among the first ones or uses other words.
const HITS: usize = 100;
/// Larger films are sent as files: they are read as a whole to look into them.
const LARGEST_FILM: u64 = 200 << 20;
/// The longer side of the first picture of a film, for others to see before they watch it.
const FIRST_PICTURE: u32 = 720;

/// Real accounts. Only this type and [`Registry`] know that there can be several.
pub(crate) struct Live {
    shared: Arc<Shared>,
    /// Taken when dropped.
    runtime: Option<Runtime>,
}

struct Shared {
    config: EngineConfig,
    changes: Arc<ChangeSet>,
    registry: Mutex<Registry>,
    accounts: Mutex<Vec<Arc<Account>>>,
    logins: Mutex<HashMap<LoginId, Login>>,
    /// The newer version that was found last.
    release: Mutex<Option<Release>>,
    /// Pictures and files that are on their way or wait to be collected.
    jobs: Mutex<HashMap<RequestId, Job>>,
    gates: Arc<Gates>,
    /// Held while an account is added, replaced or removed, so that these never overlap.
    changing: tokio::sync::Mutex<()>,
    view: View,
    /// The conversation to show as soon as the data of its account is open.
    wanted: Mutex<Option<Wanted>>,
    /// For all accounts, since there is one pair of ears.
    door: Door,
    player: Player,
    recorder: Recorder,
    /// Those that are being watched, by the request that opened them.
    films: Mutex<HashMap<RequestId, Arc<Film>>>,
    calls: Arc<Calls>,
    eyes: Eyes,
}

struct Wanted {
    request: RequestId,
    account: AccountId,
    conversation: ConversationId,
    paging: Paging,
}

pub(crate) enum Method {
    Code,
    Password(PhoneLogin),
    /// Only the number counts.
    Forgotten(PhoneLogin),
}

struct Login {
    state: LoginState,
    account: Option<AccountId>,
    cancel: CancellationToken,
    /// What a person has read in a picture.
    answers: UnboundedSender<String>,
}

/// As many as the interface draws.
const PEAKS: usize = 32;

struct Job {
    cancel: CancellationToken,
    /// How much is done, and how much there is in all.
    progress: (u64, u64),
    result: Option<Fetched>,
}

pub(crate) enum Fetched {
    Picture(Picture),
    Path(PathBuf),
    Packs(Vec<StickerPack>),
    Stickers(Vec<StickerId>),
    Members(Vec<Contact>),
    Presence(Vec<(String, i64)>),
    OwnPictures(Vec<OwnPicture>),
    Hits(Vec<(ConversationId, MessageRow)>),
    Shared(Vec<MessageRow>),
    Size(u64),
    Settings(AccountSettings),
    Reminders(Vec<Reminder>),
    Bytes(Vec<u8>),
    Code(String),
    /// The ids of those who come, and of those who do not.
    Answers(Vec<String>, Vec<String>),
    Pins(Vec<Pin>),
    Later(Vec<Later>),
    Words(Vec<Word>),
    /// Where a message is that something points to.
    Place(i64),
    Quick(Vec<QuickMessage>),
    Translation(String),
    /// Nothing, if the page says nothing about itself.
    Page(Option<LinkPreview>),
    /// And whether there are more.
    Gifs(Vec<Gif>, bool),
    GifTopics(Vec<GifTopic>),
    Board(Vec<BoardItem>),
    Poll(Box<Poll>),
    /// How loud a recording is from beginning to end.
    Peaks(Vec<u8>),
    /// With a picture of its code, or nothing.
    BankCard(BankCard, Vec<u8>),
    Film(Film),
    /// Nobody, if they cannot be found.
    Person(Option<Person>),
    Requests(FriendRequests),
    Invitations(Vec<Invitation>),
    Group(Box<GroupInfo>),
    Release(Option<Box<Release>>),
    Devices(Vec<(DeviceKind, DeviceName)>),
    Created(ConversationId),
}

/// What to do about the texts that the user has prepared.
pub(crate) enum Quick {
    Look,
    Save(QuickMessage),
    Remove(i64),
}

/// What somebody wants at the locked door.
pub(crate) enum Knock {
    Look,
    Open(Zeroizing<String>),
    Change(Zeroizing<String>, Zeroizing<String>),
}

/// What to do on the board of a group. Everyone there hears of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardAct {
    CreatePoll {
        question: String,
        options: Vec<String>,
        rules: PollRules,
    },
    /// Chooses exactly these answers, or none.
    Vote {
        poll: i64,
        options: Vec<i64>,
    },
    /// `chosen` are the ones we have chosen so far.
    AddOption {
        poll: i64,
        text: String,
        chosen: Vec<i64>,
    },
    ClosePoll(i64),
    /// Shows it at the end of the conversation again.
    SharePoll(i64),
    /// A new one without an id.
    SaveNote {
        id: Option<String>,
        text: String,
    },
    RemoveNote(String),
}

pub(crate) enum Reminding {
    Look,
    Create(String, i64, Repeat),
    /// The id first.
    Change(String, String, i64, Repeat),
    /// Whether we come.
    Answer(String, bool),
    Remove(String),
}

pub(crate) enum Pinning {
    Look,
    /// The local id of a message, and what is to be read above the conversation.
    Pin(i64, String),
    /// A note or a poll, by its id on the board.
    Item(PinKind, String),
    /// Before all others.
    First(String),
    Release(String),
}

impl Live {
    pub(crate) fn start(config: EngineConfig, changes: Arc<ChangeSet>) -> Result<Self, ErrorCode> {
        let registry = Registry::load(&config.data_dir).map_err(|_| ErrorCode::Internal)?;
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("engine")
            .enable_all()
            .build();
        let runtime = runtime.map_err(|_| ErrorCode::Internal)?;
        let (view, worker) = View::new(changes.clone());
        runtime.spawn(worker);

        let entries = registry.entries().to_vec();
        let player = Player::new(config.sound);
        let recorder = Recorder::new(config.sound);
        let coder = CoderSource::new(config.openh264.clone(), config.data_dir.join("openh264"));
        runtime.spawn(coder.clone().prepare());
        let calls = Calls::new(
            changes.clone(),
            config.sound,
            config.relay,
            coder,
            runtime.handle().clone(),
        );
        let shared = Arc::new(Shared {
            config,
            changes,
            registry: Mutex::new(registry),
            accounts: Mutex::default(),
            logins: Mutex::default(),
            jobs: Mutex::default(),
            gates: Arc::default(),
            changing: tokio::sync::Mutex::default(),
            view,
            wanted: Mutex::default(),
            release: Mutex::default(),
            door: Door::default(),
            player,
            recorder,
            films: Mutex::default(),
            calls: Arc::new(calls),
            eyes: Eyes::default(),
        });
        for entry in entries {
            if let Some(id) = entry.id() {
                let account = shared.account(id, entry.name);
                lock(&shared.accounts).push(account.clone());
                let shared = shared.clone();
                runtime.spawn(async move { shared.restore(account).await });
            }
        }
        shared.changes.mark(Change::Accounts);
        Ok(Self {
            shared,
            runtime: Some(runtime),
        })
    }

    pub(crate) fn account_infos(&self) -> Vec<AccountInfo> {
        lock(&self.shared.accounts)
            .iter()
            .map(|account| account.info())
            .collect()
    }

    pub(crate) fn conversations(&self, account: &AccountId) -> Arc<Vec<ConversationSummary>> {
        self.shared
            .find(account)
            .map(|account| account.conversations())
            .unwrap_or_default()
    }

    pub(crate) fn labels(&self, account: &AccountId) -> Arc<Vec<Label>> {
        self.shared
            .find(account)
            .map(|account| account.labels())
            .unwrap_or_default()
    }

    pub(crate) fn contacts(&self, account: &AccountId) -> Arc<Vec<Contact>> {
        self.shared
            .find(account)
            .map(|account| account.contacts())
            .unwrap_or_default()
    }

    pub(crate) fn message_window(
        &self,
        account: &AccountId,
        id: &ConversationId,
    ) -> Arc<Vec<MessageRow>> {
        let rows = self.shared.view.rows(account, id);
        match self.account(account) {
            Some(account) => account.with_own_names_in(rows),
            None => rows,
        }
    }

    pub(crate) fn page(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        paging: Paging,
    ) {
        let wanted = Wanted {
            request,
            account: *account,
            conversation: id.clone(),
            paging,
        };
        // Only what was asked for last will be shown.
        if let Some(older) = lock(&self.shared.wanted).replace(wanted) {
            self.shared.done(older.request, Err(ErrorCode::NotFound));
        }
        self.shared.show_wanted();
    }

    pub(crate) fn send(
        &self,
        request: RequestId,
        account: &AccountId,
        to: &ConversationId,
        content: Content,
        reply_to: Option<i64>,
    ) {
        let result = match self.shared.find(account) {
            None => Err(ErrorCode::NotFound),
            Some(account) => account.send(Outgoing::New {
                request: Some(request),
                to: to.clone(),
                content: Box::new(content),
                reply_to,
                with_files: false,
            }),
        };
        self.shared.failed(request, result);
    }

    pub(crate) fn send_later(
        &self,
        request: RequestId,
        account: &AccountId,
        to: &ConversationId,
        content: Content,
        due_ms: i64,
    ) {
        let to = to.clone();
        self.with_account(request, account, async move |_, account| {
            account.send_later(&to, due_ms, content).await
        });
    }

    pub(crate) fn load_later(&self, request: RequestId, account: &AccountId, to: &ConversationId) {
        let to = to.clone();
        self.start_job(request, account, async move |_, account| {
            let store = account.store().ok_or(ErrorCode::Unavailable)?;
            let later = store.later(&to).await.map_err(|_| ErrorCode::Internal)?;
            Ok(Fetched::Later(later))
        });
    }

    pub(crate) fn decide_later(
        &self,
        request: RequestId,
        account: &AccountId,
        id: i64,
        send: bool,
    ) {
        self.with_account(request, account, async move |_, account| {
            if send {
                account.send_later_now(id).await
            } else {
                account.remove_later(id).await
            }
        });
    }

    pub(crate) fn retry_send(&self, request: RequestId, account: &AccountId, local_id: i64) {
        let result = match self.shared.find(account) {
            None => Err(ErrorCode::NotFound),
            Some(account) => account.send(Outgoing::Retry { request, local_id }),
        };
        self.shared.failed(request, result);
    }

    /// Pictures become one album. `words` go with a single picture and otherwise follow.
    pub(crate) fn send_files(
        &self,
        request: RequestId,
        account: &AccountId,
        to: &ConversationId,
        paths: Vec<PathBuf>,
        words: String,
    ) {
        let Some(account) = self.shared.find(account) else {
            return self.shared.done(request, Err(ErrorCode::NotFound));
        };
        let (shared, to) = (self.shared.clone(), to.clone());
        let send = async move || {
            let looks = spawn_blocking(move || {
                paths
                    .iter()
                    .map(|path| LocalFile::look(path))
                    .collect::<Result<Vec<_>, _>>()
            });
            let files = looks.await.map_err(|_| ErrorCode::Internal)??;
            if files.is_empty() {
                return Err(ErrorCode::Rejected);
            }
            let mut looked = Vec::with_capacity(files.len());
            for file in files {
                let film = first_picture(&account, &file).await;
                looked.push((file, film));
            }
            let messages = messages_with(looked, &words, account.next_number());
            if messages.is_empty() {
                return Err(ErrorCode::Rejected);
            }
            let mut messages = messages.into_iter();
            while let Some(content) = messages.next() {
                account.send(Outgoing::New {
                    // The last one answers for all.
                    request: (messages.len() == 0).then_some(request),
                    to: to.clone(),
                    content: Box::new(content),
                    reply_to: None,
                    with_files: true,
                })?;
            }
            Ok(())
        };
        self.spawn(async move { shared.failed(request, send().await) });
    }

    pub(crate) fn sending_progress(
        &self,
        account: &AccountId,
        local_id: i64,
    ) -> Option<(u64, u64)> {
        self.shared.find(account)?.sending_progress(local_id)
    }

    pub(crate) fn cancel_sending(&self, account: &AccountId, local_id: i64) {
        if let Some(account) = self.shared.find(account) {
            account.cancel_sending(local_id);
        }
    }

    pub(crate) fn react(
        &self,
        request: RequestId,
        account: &AccountId,
        local_id: i64,
        icon: String,
    ) {
        self.with_account(request, account, async move |_, account| {
            account.react(local_id, icon).await
        });
    }

    pub(crate) fn recall(&self, request: RequestId, account: &AccountId, local_ids: Vec<i64>) {
        self.with_account(request, account, async move |_, account| {
            account.recall(&local_ids).await
        });
    }

    pub(crate) fn hide(&self, request: RequestId, account: &AccountId, local_ids: Vec<i64>) {
        self.with_account(request, account, async move |_, account| {
            let mut result = Ok(());
            for local_id in local_ids {
                result = result.and(account.hide(local_id).await);
            }
            result
        });
    }

    pub(crate) fn bring_back(&self, request: RequestId, account: &AccountId, local_ids: Vec<i64>) {
        self.with_account(request, account, async move |_, account| {
            let mut result = Ok(());
            for local_id in local_ids {
                result = result.and(account.bring_back(local_id).await);
            }
            result
        });
    }

    pub(crate) fn mark_read(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        tell: bool,
    ) {
        // What arrives before this is done has not been seen.
        let shown = self.message_window(account, id);
        let until = shown.iter().map(|row| row.local_id).max();
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.mark_read(&id, until, tell).await
        });
    }

    pub(crate) fn set_pinned(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        pinned: bool,
    ) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.set_pinned(&id, pinned).await
        });
    }

    pub(crate) fn mute(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        seconds: i64,
    ) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.mute(&id, seconds).await
        });
    }

    pub(crate) fn set_label(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        label: Option<i64>,
    ) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.set_label(&id, label).await
        });
    }

    pub(crate) fn find_person(&self, request: RequestId, account: &AccountId, phone: &str) {
        let phone = phone.to_owned();
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let found = im_contacts::find_by_phone(&account.http, &session, &phone).await?;
            let Some(found) = found else {
                return Ok(Fetched::Person(None));
            };
            // Only the profile tells how we stand.
            let whole = im_contacts::profile(&account.http, &session, &found.id).await;
            Ok(Fetched::Person(Some(whole.unwrap_or(found))))
        });
    }

    pub(crate) fn load_me(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async move |shared, account| {
            let session = account.session()?;
            let (me, large) = tokio::join!(
                im_contacts::me(&account.http, &session),
                im_contacts::large_avatar(&account.http, &session, &session.remote_uid)
            );
            let mut me = me?;
            me.large_avatar = large;
            shared
                .rename(&account, &session.remote_uid, &me.own_name)
                .await;
            account.set_avatar(&me.avatar).await;
            Ok(Fetched::Person(Some(me)))
        });
    }

    pub(crate) fn load_my_pictures(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async |_, account| {
            let session = account.session()?;
            let pictures = im_contacts::my_pictures(&account.http, &session).await?;
            Ok(Fetched::OwnPictures(pictures))
        });
    }

    pub(crate) fn change_me(&self, request: RequestId, account: &AccountId, change: OwnChange) {
        self.start_job(request, account, async move |shared, account| {
            let session = account.session()?;
            let number = account.next_number();
            im_contacts::change_me(&account.http, &session, number, &change).await?;
            let me = im_contacts::me(&account.http, &session).await?;
            shared
                .rename(&account, &session.remote_uid, &me.own_name)
                .await;
            account.set_avatar(&me.avatar).await;
            Ok(Fetched::Person(Some(me)))
        });
    }

    pub(crate) fn load_profile(&self, request: RequestId, account: &AccountId, id: &str) {
        let id = id.to_owned();
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let mut person = im_contacts::profile(&account.http, &session, &id).await?;
            person.is_blocked |= account.refused_officials().await.contains(&id);
            Ok(Fetched::Person(Some(person)))
        });
    }

    pub(crate) fn load_person(&self, request: RequestId, account: &AccountId, id: &str) {
        let id = id.to_owned();
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let id = im_chat::person_behind(&account.http, &session, &id).await?;
            let (profile, groups, large) = tokio::join!(
                im_contacts::profile(&account.http, &session, &id),
                im_contacts::groups_with(&account.http, &session, &id),
                im_contacts::large_avatar(&account.http, &session, &id)
            );
            let mut person = profile?;
            person.large_avatar = large;
            person.groups = groups;
            person.is_blocked |= account.refused_officials().await.contains(&id);
            // The list knows the name we gave them.
            let known = account.contacts();
            let ours = known.iter().find(|contact| {
                contact.id.kind == ConversationKind::Direct && contact.id.remote_id == id
            });
            if let Some(ours) = ours {
                person.name.clone_from(&ours.name);
            }
            Ok(Fetched::Person(Some(person)))
        });
    }

    pub(crate) fn load_friend_requests(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async |_, account| {
            let session = account.session()?;
            let requests = im_contacts::friend_requests(&account.http, &session).await?;
            Ok(Fetched::Requests(requests))
        });
    }

    pub(crate) fn load_reminder_answers(&self, request: RequestId, account: &AccountId, id: &str) {
        let id = id.to_owned();
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let (come, stay_away) = im_chat::reminder_answers(&account.http, &session, &id).await?;
            Ok(Fetched::Answers(come, stay_away))
        });
    }

    pub(crate) fn load_presence(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async |_, account| {
            let session = account.session()?;
            let seen = im_contacts::last_seen(&account.http, &session).await?;
            Ok(Fetched::Presence(seen))
        });
    }

    pub(crate) fn load_blocked(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async |_, account| {
            let session = account.session()?;
            let mut blocked = im_contacts::blocked(&account.http, &session).await?;
            // The list knows the names we gave them.
            let known = account.contacts();
            for person in &mut blocked {
                if let Some(ours) = known.iter().find(|contact| contact.id == person.id) {
                    person.name.clone_from(&ours.name);
                }
            }
            Ok(Fetched::Members(blocked))
        });
    }

    pub(crate) fn befriend(
        &self,
        request: RequestId,
        account: &AccountId,
        person: &str,
        act: FriendAct,
    ) {
        let person = person.to_owned();
        self.with_account(request, account, async move |_, account| {
            account.befriend(&person, act).await
        });
    }

    pub(crate) fn load_group(&self, request: RequestId, account: &AccountId, group: &str) {
        let group = group.to_owned();
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let info = im_contacts::load_group(&account.http, &session, &group).await?;
            Ok(Fetched::Group(Box::new(account.with_own_names(info))))
        });
    }

    pub(crate) fn look_at_link(&self, request: RequestId, account: &AccountId, link: &str) {
        let link = link.to_owned();
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let info = im_contacts::look_at_link(&account.http, &session, &link).await?;
            Ok(Fetched::Group(Box::new(account.with_own_names(info))))
        });
    }

    pub(crate) fn group_act(
        &self,
        request: RequestId,
        account: &AccountId,
        group: &str,
        act: GroupAct,
    ) {
        let group = group.to_owned();
        self.with_account(request, account, async move |_, account| {
            let session = account.session()?;
            let result = im_contacts::group_act(&account.http, &session, &group, &act).await;
            // Also after a failure: some of it may have been done.
            account.reload_directory(&session).await?;
            result
        });
    }

    pub(crate) fn create_group(
        &self,
        request: RequestId,
        account: &AccountId,
        name: &str,
        people: &[String],
    ) {
        let (name, people) = (name.to_owned(), people.to_vec());
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let number = account.next_number();
            let made = im_contacts::create_group(&account.http, &session, number, &name, &people);
            let id = ConversationId {
                kind: ConversationKind::Group,
                remote_id: made.await?,
            };
            account.reload_directory(&session).await?;
            Ok(Fetched::Created(id))
        });
    }

    pub(crate) fn load_invitations(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async |_, account| {
            let session = account.session()?;
            let list = im_contacts::invitations(&account.http, &session).await?;
            Ok(Fetched::Invitations(list))
        });
    }

    pub(crate) fn answer_invitation(
        &self,
        request: RequestId,
        account: &AccountId,
        group: &str,
        yes: bool,
    ) {
        let group = group.to_owned();
        self.with_account(request, account, async move |_, account| {
            let session = account.session()?;
            if !yes {
                return im_contacts::decline_invitation(&account.http, &session, &group).await;
            }
            im_contacts::accept_invitation(&account.http, &session, &group).await?;
            account.reload_directory(&session).await
        });
    }

    pub(crate) fn join_group(&self, request: RequestId, account: &AccountId, link: &str) {
        let link = link.to_owned();
        self.with_account(request, account, async move |_, account| {
            let session = account.session()?;
            im_contacts::join(&account.http, &session, &link).await?;
            account.reload_directory(&session).await
        });
    }

    pub(crate) fn change_label(
        &self,
        request: RequestId,
        account: &AccountId,
        change: LabelChange,
    ) {
        self.with_account(request, account, async move |_, account| {
            account.change_label(change).await
        });
    }

    pub(crate) fn set_aside(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        is_aside: bool,
    ) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.set_aside(&id, is_aside).await
        });
    }

    pub(crate) fn set_two_boxes(&self, request: RequestId, account: &AccountId, on: bool) {
        self.with_account(request, account, async move |_, account| {
            account.set_two_boxes(on).await
        });
    }

    pub(crate) fn set_marked(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        marked: bool,
    ) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.set_marked(&id, marked).await
        });
    }

    pub(crate) fn set_hidden(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        hidden: bool,
    ) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.set_hidden(&id, hidden).await
        });
    }

    pub(crate) fn set_hidden_pin(
        &self,
        request: RequestId,
        account: &AccountId,
        old: &str,
        new: &str,
    ) {
        let (old, new) = (old.to_owned(), new.to_owned());
        self.with_account(request, account, async move |_, account| {
            account.set_hidden_pin(&old, &new).await
        });
    }

    pub(crate) fn set_lifetime(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        lifetime_ms: i64,
    ) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.set_lifetime(&id, lifetime_ms).await
        });
    }

    pub(crate) fn clear_conversation(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
    ) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.clear(&id).await
        });
    }

    pub(crate) fn tell_typing(&self, request: RequestId, account: &AccountId, id: &ConversationId) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.tell_typing(&id).await
        });
    }

    pub(crate) fn load_members(&self, request: RequestId, account: &AccountId, group: &str) {
        let group = group.to_owned();
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let members = im_contacts::fetch_members(&account.http, &session, &group).await?;
            Ok(Fetched::Members(members))
        });
    }

    /// Changes one of them first if it is given.
    pub(crate) fn account_settings(
        &self,
        request: RequestId,
        account: &AccountId,
        change: Option<(String, i64)>,
    ) {
        self.start_job(request, account, async move |_, account| {
            let (http, session) = (&account.http, account.session()?);
            let settings = match change {
                Some((name, value)) => {
                    im_auth::change_setting(http, &session, &name, value).await?
                }
                None => im_auth::fetch_settings(http, &session).await?,
            };
            Ok(Fetched::Settings(settings))
        });
    }

    pub(crate) fn reopen(&self, request: RequestId, account: &AccountId) {
        self.with_account(request, account, async |shared, account| {
            let _guard = shared.changing.lock().await;
            if account.info().status != AccountStatus::Unavailable {
                return Ok(());
            }
            account.set_status(AccountStatus::Connecting);
            shared.restore(account.clone()).await;
            match account.info().status {
                AccountStatus::Unavailable => Err(ErrorCode::Unavailable),
                _ => Ok(()),
            }
        });
    }

    pub(crate) fn sign_out(&self, request: RequestId, account: &AccountId) {
        self.with_account(request, account, async |shared, account| {
            let _guard = shared.changing.lock().await;
            if account.info().status == AccountStatus::Unavailable {
                return Err(ErrorCode::Unavailable);
            }
            account.stop().await;
            account.set_status(AccountStatus::Expired);
            account.refresh_shown().await;
            let forgotten = spawn_blocking(move || account.vault.forget_session()).await;
            forgotten
                .ok()
                .and_then(Result::ok)
                .ok_or(ErrorCode::Internal)
        });
    }

    pub(crate) fn passcode(&self, request: RequestId, knock: Knock) {
        let shared = self.shared.clone();
        self.spawn(async move {
            let work = shared.clone();
            let done = spawn_blocking(move || work.knock(&knock)).await;
            shared.done(request, done.unwrap_or(Err(ErrorCode::Internal)));
        });
    }

    pub(crate) fn passcode_wait(&self) -> Duration {
        self.shared.door.wait()
    }

    pub(crate) fn forget_passcode(&self, request: RequestId) {
        let shared = self.shared.clone();
        self.spawn(async move {
            let accounts = lock(&shared.accounts).clone();
            let mut result = Ok(());
            for account in accounts {
                result = result.and(shared.clone().delete_account(account).await);
            }
            // The code goes last: nobody gets to see what could not be deleted.
            if result.is_ok() {
                let secrets = shared.config.secrets.clone();
                let removed = spawn_blocking(move || Passcode::new(secrets).remove()).await;
                let removed = removed.ok().and_then(Result::ok);
                result = removed.ok_or(ErrorCode::Unavailable);
            }
            shared.done(request, result);
        });
    }

    pub(crate) fn delete_data(&self, request: RequestId, account: &AccountId) {
        self.with_account(request, account, Shared::delete_account);
    }

    pub(crate) fn start_login(&self, id: LoginId, method: Method, renew: Option<AccountId>) {
        let cancel = CancellationToken::new();
        let (sender, answers) = unbounded_channel();
        let login = Login {
            state: LoginState::Requesting,
            account: None,
            cancel: cancel.clone(),
            answers: sender,
        };
        lock(&self.shared.logins).insert(id, login);
        let shared = self.shared.clone();
        self.spawn(async move {
            // Ends by itself when cancelled, so that nothing is left half done.
            shared.log_in(id, method, renew, answers, cancel).await;
        });
    }

    pub(crate) fn answer_login(&self, id: LoginId, letters: String) {
        if let Some(login) = lock(&self.shared.logins).get(&id) {
            let _ = login.answers.send(letters);
        }
    }

    pub(crate) fn login_state(&self, id: LoginId) -> Option<LoginState> {
        lock(&self.shared.logins)
            .get(&id)
            .map(|login| login.state.clone())
    }

    pub(crate) fn login_account(&self, id: LoginId) -> Option<AccountId> {
        lock(&self.shared.logins).get(&id)?.account
    }

    pub(crate) fn cancel_login(&self, id: LoginId) {
        if let Some(login) = lock(&self.shared.logins).remove(&id) {
            login.cancel.cancel();
        }
    }

    pub(crate) fn load_picture(
        &self,
        request: RequestId,
        account: &AccountId,
        url: &str,
        frame: Frame,
    ) {
        let url = url.to_owned();
        self.start_job(request, account, async move |_, account| {
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            let picture = media.picture(url, frame).await?;
            Ok(Fetched::Picture(picture))
        });
    }

    /// Does something about them first, and ends with those that there are then.
    pub(crate) fn reminders(
        &self,
        request: RequestId,
        account: &AccountId,
        of: &ConversationId,
        first: Reminding,
    ) {
        let of = of.clone();
        self.start_job(request, account, async move |_, account| {
            let (http, session) = (&account.http, account.session()?);
            match first {
                Reminding::Look => {}
                Reminding::Create(title, start, repeat) => {
                    im_chat::create_reminder(http, &session, &of, &title, start, repeat).await?;
                }
                Reminding::Change(id, title, start, repeat) => {
                    let known = im_chat::reminders(http, &session, &of).await?;
                    let old = known.iter().find(|one| one.id == id);
                    let old = old.ok_or(ErrorCode::NotFound)?;
                    im_chat::change_reminder(http, &session, &of, old, &title, start, repeat)
                        .await?;
                }
                Reminding::Answer(id, comes) => {
                    if of.kind != ConversationKind::Group {
                        return Err(ErrorCode::Rejected);
                    }
                    im_chat::answer_reminder(http, &session, &of.remote_id, &id, comes).await?;
                }
                Reminding::Remove(id) => {
                    im_chat::remove_reminder(http, &session, &of, &id).await?;
                }
            }
            let reminders = im_chat::reminders(http, &session, &of).await?;
            Ok(Fetched::Reminders(reminders))
        });
    }

    pub(crate) fn load_words(&self, request: RequestId, account: &AccountId, url: &str) {
        let url = url.to_owned();
        self.start_job(request, account, async move |shared, account| {
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            let picture = media.picture(url, eyes::LARGEST).await?;
            Ok(Fetched::Words(shared.eyes.read(picture).await?))
        });
    }

    pub(crate) fn close_eyes(&self) {
        let shared = self.shared.clone();
        self.spawn(async move { shared.eyes.close().await });
    }

    /// Does something about them first, and ends with those that there are then.
    pub(crate) fn pins(
        &self,
        request: RequestId,
        account: &AccountId,
        of: &ConversationId,
        first: Pinning,
    ) {
        let of = of.clone();
        self.start_job(request, account, async move |_, account| {
            let (http, session) = (&account.http, account.session()?);
            match first {
                Pinning::Look => {}
                Pinning::Pin(local_id, words) => {
                    let message = account.quote(&of, local_id).await;
                    let mut message = message.ok_or(ErrorCode::NotFound)?;
                    message.text = words;
                    im_chat::pin(http, &session, &of, &message).await?;
                }
                Pinning::Item(kind, item) => {
                    im_chat::pin_item(http, &session, &of.remote_id, kind, &item).await?;
                }
                Pinning::First(id) => im_chat::pin_order(http, &session, &of, &id).await?,
                Pinning::Release(id) => im_chat::unpin(http, &session, &of, &id).await?,
            }
            let pins = im_chat::pins(http, &session, &of).await?;
            Ok(Fetched::Pins(pins))
        });
    }

    pub(crate) fn find_original(
        &self,
        request: RequestId,
        account: &AccountId,
        of: &ConversationId,
        server_id: &str,
        client_id: &str,
    ) {
        let (of, ids) = (of.clone(), (server_id.to_owned(), client_id.to_owned()));
        self.start_job(request, account, async move |_, account| {
            let store = account.store().ok_or(ErrorCode::Unavailable)?;
            let found = store.original(&of, &ids.0, &ids.1).await;
            let found = found.map_err(|_| ErrorCode::Internal)?;
            Ok(Fetched::Place(found.ok_or(ErrorCode::NotFound)?))
        });
    }

    pub(crate) fn quick_messages(&self, request: RequestId, account: &AccountId, what: Quick) {
        self.start_job(request, account, async move |_, account| {
            let (http, session) = (&account.http, account.session()?);
            match what {
                Quick::Look => {}
                Quick::Save(message) => {
                    im_chat::save_quick_message(http, &session, &message).await?;
                }
                Quick::Remove(id) => im_chat::remove_quick_message(http, &session, id).await?,
            }
            let messages = im_chat::quick_messages(http, &session).await?;
            Ok(Fetched::Quick(messages))
        });
    }

    pub(crate) fn translate(
        &self,
        request: RequestId,
        account: &AccountId,
        local_id: i64,
        part: String,
        into: String,
    ) {
        self.start_job(request, account, async move |_, account| {
            Ok(Fetched::Translation(
                account.translate(local_id, &part, &into).await?,
            ))
        });
    }

    pub(crate) fn load_gifs(
        &self,
        request: RequestId,
        account: &AccountId,
        words: String,
        from: usize,
    ) {
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let (gifs, more) = im_chat::find_gifs(&account.http, &session, &words, from).await?;
            Ok(Fetched::Gifs(gifs, more))
        });
    }

    pub(crate) fn load_gif_topics(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async |_, account| {
            let session = account.session()?;
            let topics = im_chat::gif_topics(&account.http, &session).await?;
            Ok(Fetched::GifTopics(topics))
        });
    }

    pub(crate) fn preview_link(&self, request: RequestId, account: &AccountId, link: String) {
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let page = im_chat::look_at_link(&account.http, &session, &link).await?;
            Ok(Fetched::Page(page))
        });
    }

    pub(crate) fn calls(&self) -> &Arc<Calls> {
        &self.shared.calls
    }

    pub(crate) fn call(&self, request: RequestId, account: &AccountId, person: &str, shows: bool) {
        let person = person.to_owned();
        self.with_account(request, account, async move |shared, account| {
            shared.calls.start(&account, &person, shows)
        });
    }

    pub(crate) fn call_group(
        &self,
        request: RequestId,
        account: &AccountId,
        group: &str,
        people: Vec<String>,
        shows: bool,
    ) {
        let group = group.to_owned();
        self.with_account(request, account, async move |shared, account| {
            let session = account.session()?;
            // Those who are called see its name and its picture.
            let info = im_contacts::load_group(&account.http, &session, &group).await?;
            let called = GroupToCall {
                group,
                name: info.name,
                avatar: info.avatar,
                people,
                is_video: shows,
            };
            shared.calls.start_room(&account, called)
        });
    }

    pub(crate) fn find_devices(&self, request: RequestId) {
        self.start_common_job(request, async move |shared| {
            let sound = shared.config.sound;
            let find = move || {
                let kinds = [
                    DeviceKind::Microphone,
                    DeviceKind::Loudspeaker,
                    DeviceKind::Camera,
                ];
                let all = kinds.map(|kind| {
                    let devices = im_codec::devices(sound, kind).into_iter();
                    devices.map(move |device| (kind, device))
                });
                all.into_iter().flatten().collect()
            };
            let found = tokio::task::spawn_blocking(find).await;
            found
                .map(Fetched::Devices)
                .map_err(|_| ErrorCode::Unavailable)
        });
    }

    pub(crate) fn look_for_update(&self, request: RequestId, current: &str) {
        let current = current.to_owned();
        self.start_common_job(request, async move |shared| {
            let release = shared.config.updates.look(&current).await?;
            lock(&shared.release).clone_from(&release);
            Ok(Fetched::Release(release.map(Box::new)))
        });
    }

    pub(crate) fn fetch_update(&self, request: RequestId, ending: &str, folder: &Path) {
        let (ending, folder) = (ending.to_owned(), folder.to_owned());
        self.start_common_job(request, async move |shared| {
            let release = lock(&shared.release).clone().ok_or(ErrorCode::NotFound)?;
            let progress = |done, all| shared.progressed(request, done, all);
            let updates = &shared.config.updates;
            let path = updates.download(&release, &ending, &folder, progress);
            Ok(Fetched::Path(path.await?))
        });
    }

    pub(crate) fn account(&self, account: &AccountId) -> Option<Arc<Account>> {
        self.shared.find(account)
    }

    pub(crate) fn bring_history(&self, request: RequestId, account: &AccountId, from_ms: i64) {
        self.start_job(request, account, async move |_, account| {
            let patience = im_chat::Patience::default();
            let count = account.bring_history(request, from_ms, patience).await?;
            Ok(Fetched::Size(count))
        });
    }

    pub(crate) fn back_up(
        &self,
        request: RequestId,
        account: &AccountId,
        to: &Path,
        password: &str,
    ) {
        let (to, password) = (to.to_owned(), Zeroizing::new(password.to_owned()));
        self.start_job(request, account, async move |shared, account| {
            let progressed = move |done, all| shared.progressed(request, done, all);
            let count = account.back_up(&to, &password, progressed).await?;
            Ok(Fetched::Size(count))
        });
    }

    pub(crate) fn offer_history(&self, request: RequestId, account: &AccountId, code: &str) {
        let code = Zeroizing::new(code.to_owned());
        self.start_job(request, account, async move |shared, account| {
            let progressed = move |done, all| shared.progressed(request, done, all);
            let count = account.offer_history(&code, progressed).await?;
            Ok(Fetched::Size(count))
        });
    }

    pub(crate) fn fetch_history(
        &self,
        request: RequestId,
        account: &AccountId,
        code: &str,
        address: &str,
    ) {
        let (code, address) = (Zeroizing::new(code.to_owned()), address.to_owned());
        self.start_job(request, account, async move |shared, account| {
            let progressed = move |done, all| shared.progressed(request, done, all);
            let count = account.fetch_history(&code, &address, progressed).await?;
            Ok(Fetched::Size(count))
        });
    }

    pub(crate) fn encrypt(&self, request: RequestId, account: &AccountId, id: &ConversationId) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.seal(&id).await
        });
    }

    pub(crate) fn load_safety_code(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
    ) {
        let id = id.clone();
        self.start_job(request, account, async move |_, account| {
            Ok(Fetched::Code(account.safety_code(&id).await?))
        });
    }

    pub(crate) fn trust(&self, request: RequestId, account: &AccountId, id: &ConversationId) {
        let id = id.clone();
        self.with_account(request, account, async move |_, account| {
            account.trust(&id).await
        });
    }

    pub(crate) fn back_up_for_phone(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async move |shared, account| {
            let progressed = move |done, all| shared.progressed(request, done, all);
            let count = account.back_up_for_phone(progressed).await?;
            Ok(Fetched::Size(count))
        });
    }

    pub(crate) fn take_in(
        &self,
        request: RequestId,
        account: &AccountId,
        from: &Path,
        password: &str,
    ) {
        let (from, password) = (from.to_owned(), Zeroizing::new(password.to_owned()));
        self.start_job(request, account, async move |shared, account| {
            let progressed = move |done, all| shared.progressed(request, done, all);
            let count = account.take_in(from, password, progressed).await?;
            Ok(Fetched::Size(count))
        });
    }

    pub(crate) fn load_board(&self, request: RequestId, account: &AccountId, group: &str) {
        let group = group.to_owned();
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let items = im_chat::board(&account.http, &session, &group).await?;
            Ok(Fetched::Board(items))
        });
    }

    pub(crate) fn load_poll(&self, request: RequestId, account: &AccountId, poll: i64) {
        self.start_job(request, account, async move |_, account| {
            let session = account.session()?;
            let poll = im_chat::poll(&account.http, &session, poll).await?;
            Ok(Fetched::Poll(Box::new(poll)))
        });
    }

    pub(crate) fn board_act(
        &self,
        request: RequestId,
        account: &AccountId,
        group: &str,
        act: BoardAct,
    ) {
        let group = group.to_owned();
        self.with_account(request, account, async move |shared, account| {
            let (http, session) = (&account.http, account.session()?);
            match act {
                BoardAct::CreatePoll {
                    question,
                    options,
                    rules,
                } => {
                    im_chat::create_poll(http, &session, &group, &question, &options, &rules)
                        .await?;
                }
                BoardAct::Vote { poll, options } => {
                    im_chat::vote(http, &session, poll, &options).await?;
                }
                BoardAct::AddOption { poll, text, chosen } => {
                    im_chat::add_option(http, &session, poll, &text, &chosen).await?;
                }
                BoardAct::ClosePoll(poll) => im_chat::close_poll(http, &session, poll).await?,
                BoardAct::SharePoll(poll) => im_chat::share_poll(http, &session, poll).await?,
                BoardAct::SaveNote { id, text } => {
                    im_chat::save_note(http, &session, &group, id.as_deref(), &text).await?;
                }
                BoardAct::RemoveNote(note) => {
                    let of = ConversationId {
                        kind: ConversationKind::Group,
                        remote_id: group,
                    };
                    im_chat::remove_reminder(http, &session, &of, &note).await?;
                }
            }
            shared.changes.mark(Change::Reminders(account.id));
            Ok(())
        });
    }

    pub(crate) fn player(&self) -> &Player {
        &self.shared.player
    }

    pub(crate) fn play_voice(&self, request: RequestId, account: &AccountId, url: &str) {
        let url = url.to_owned();
        self.start_job(request, account, async move |shared, account| {
            // The one that is there already goes on where it stands.
            if let Some(sound) = shared.player.holds(&url) {
                shared.player.resume().map_err(|_| ErrorCode::Unavailable)?;
                return Ok(Fetched::Peaks(sound.peaks(PEAKS)));
            }
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            let bytes = media.bytes(url.clone()).await?;
            let decoded = spawn_blocking(move || {
                Sound::decode(&bytes).map(|sound| (sound.peaks(PEAKS), sound))
            });
            let decoded = decoded.await.map_err(|_| ErrorCode::Internal)?;
            let (peaks, sound) = decoded.map_err(|_| ErrorCode::Rejected)?;
            let played = shared.player.play(&url, Arc::new(sound));
            played.map_err(|_| ErrorCode::Unavailable)?;
            Ok(Fetched::Peaks(peaks))
        });
    }

    pub(crate) fn forward(
        &self,
        request: RequestId,
        account: &AccountId,
        local_ids: Vec<i64>,
        to: Vec<ConversationId>,
    ) {
        let Some(account) = self.shared.find(account) else {
            return self.shared.done(request, Err(ErrorCode::NotFound));
        };
        let shared = self.shared.clone();
        let send = async move || {
            let mut contents = Vec::new();
            for local_id in local_ids {
                contents.push(account.to_pass_on(local_id).await?);
            }
            let mut left = contents.len() * to.len();
            if left == 0 {
                return Err(ErrorCode::Rejected);
            }
            for to in to {
                for content in &contents {
                    left -= 1;
                    account.send(Outgoing::New {
                        // The last one answers for all.
                        request: (left == 0).then_some(request),
                        to: to.clone(),
                        content: Box::new(content.clone()),
                        reply_to: None,
                        with_files: content.kind != MessageKind::Text,
                    })?;
                }
            }
            Ok(())
        };
        self.spawn(async move { shared.failed(request, send().await) });
    }

    pub(crate) fn send_contact(
        &self,
        request: RequestId,
        account: &AccountId,
        to: &ConversationId,
        person: &str,
    ) {
        let Some(account) = self.shared.find(account) else {
            return self.shared.done(request, Err(ErrorCode::NotFound));
        };
        let (shared, to, person) = (self.shared.clone(), to.clone(), person.to_owned());
        let send = async move || {
            let store = account.store().ok_or(ErrorCode::Internal)?;
            let known = store.contacts().await.map_err(|_| ErrorCode::Internal)?;
            let is_it =
                |c: &Contact| c.id.kind == ConversationKind::Direct && c.id.remote_id == person;
            let contact = known.into_iter().find(is_it).ok_or(ErrorCode::NotFound)?;
            account.send(Outgoing::New {
                request: Some(request),
                to,
                content: Box::new(Content {
                    kind: MessageKind::Contact,
                    body: contact.name.clone(),
                    attachment: Some(Attachment {
                        url: format!("https://zalo.me/#uid={person}"),
                        thumb: contact.avatar,
                        name: contact.name,
                        ..Attachment::default()
                    }),
                    ..Content::default()
                }),
                reply_to: None,
                with_files: true,
            })
        };
        self.spawn(async move { shared.failed(request, send().await) });
    }

    pub(crate) fn recorder(&self) -> &Recorder {
        &self.shared.recorder
    }

    pub(crate) fn start_recording(&self, request: RequestId) {
        let shared = self.shared.clone();
        self.spawn(async move {
            // What is heard would be recorded.
            shared.player.pause();
            let opened = {
                let shared = shared.clone();
                spawn_blocking(move || shared.recorder.start()).await
            };
            let opened = opened.ok().and_then(Result::ok);
            shared.done(request, opened.ok_or(ErrorCode::Unavailable));
        });
    }

    pub(crate) fn send_recording(
        &self,
        request: RequestId,
        account: &AccountId,
        to: &ConversationId,
    ) {
        // At once, so that nothing more is heard.
        let recording = self.shared.recorder.finish();
        let Some(account) = self.shared.find(account) else {
            return self.shared.done(request, Err(ErrorCode::NotFound));
        };
        let (shared, to) = (self.shared.clone(), to.clone());
        let send = async move || {
            let recording = recording.ok_or(ErrorCode::Rejected)?;
            let duration_ms = recording.duration_ms();
            let encoded = spawn_blocking(move || recording.encode()).await;
            let bytes = encoded
                .ok()
                .and_then(Result::ok)
                .ok_or(ErrorCode::Internal)?;
            let attachment = Attachment {
                url: format!("{RECORDING}:{}", account.next_number()),
                size: bytes.len() as u64,
                duration_ms,
                ..Attachment::default()
            };
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            media.keep(attachment.url.clone(), bytes).await?;
            account.send(Outgoing::New {
                request: Some(request),
                to,
                content: Box::new(Content {
                    kind: MessageKind::Voice,
                    attachment: Some(attachment),
                    ..Content::default()
                }),
                reply_to: None,
                with_files: true,
            })
        };
        self.spawn(async move { shared.failed(request, send().await) });
    }

    pub(crate) fn open_film(
        &self,
        request: RequestId,
        account: &AccountId,
        url: &str,
        silent: bool,
    ) {
        let url = url.to_owned();
        self.start_job(request, account, async move |shared, account| {
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            let progress = |done, all| shared.progressed(request, done, all);
            let show = media.show(url, progress).await?;
            let sound = if silent {
                Output::Nowhere
            } else {
                shared.config.sound
            };
            let mut unwatched = Unwatched(None);
            let reel: Arc<dyn Reel> = match show {
                Show::Whole(bytes) => Arc::new(bytes),
                Show::InParts(reel) => {
                    unwatched.0 = Some(reel.clone());
                    reel
                }
            };
            let opened = spawn_blocking(move || Film::watch(reel, sound)).await;
            let film = opened.map_err(|_| ErrorCode::Internal)?;
            let film = film.map_err(|_| ErrorCode::Rejected)?;
            // From here on, the film itself closes it.
            unwatched.0 = None;
            Ok(Fetched::Film(film))
        });
    }

    pub(crate) fn show_film(&self, request: RequestId) -> bool {
        let Some(Fetched::Film(film)) = self.take_result(request) else {
            return false;
        };
        lock(&self.shared.films).insert(request, Arc::new(film));
        true
    }

    pub(crate) fn film(&self, request: RequestId) -> Option<Arc<Film>> {
        lock(&self.shared.films).get(&request).cloned()
    }

    pub(crate) fn close_film(&self, request: RequestId) {
        self.cancel(request);
        // Its thread ends outside the lock.
        let closed = lock(&self.shared.films).remove(&request);
        drop(closed);
    }

    pub(crate) fn read_voice(&self, request: RequestId, account: &AccountId, local_id: i64) {
        self.with_account(request, account, async move |_, account| {
            account.read_voice(local_id).await
        });
    }

    pub(crate) fn load_exactly(
        &self,
        request: RequestId,
        account: &AccountId,
        url: &str,
        sum: &str,
    ) {
        let (url, sum) = (url.to_owned(), sum.to_owned());
        self.start_job(request, account, async move |_, account| {
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            let bytes = media.bytes(url).await?;
            let ours: String = Sha256::digest(&bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if ours != sum {
                log::warn!("a file of the service is not the one that was expected");
                return Err(ErrorCode::Rejected);
            }
            Ok(Fetched::Bytes(bytes))
        });
    }

    pub(crate) fn load_bank_card(&self, request: RequestId, account: &AccountId, url: &str) {
        let url = url.to_owned();
        self.start_job(request, account, async move |_, account| {
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            let page = String::from_utf8(media.bytes(url).await?);
            let card = page.ok().and_then(|page| im_chat::parse_bank_card(&page));
            let card = card.ok_or(ErrorCode::Rejected)?;
            let code = card.code().and_then(|code| im_auth::draw_code(&code));
            Ok(Fetched::BankCard(card, code.unwrap_or_default()))
        });
    }

    pub(crate) fn save_file(
        &self,
        request: RequestId,
        account: &AccountId,
        url: &str,
        folder: &Path,
        name: &str,
    ) {
        let (url, folder, name) = (url.to_owned(), folder.to_owned(), name.to_owned());
        self.start_job(request, account, async move |shared, account| {
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            let progress = |done, all| shared.progressed(request, done, all);
            let path = media.save(&url, &folder, &name, progress).await?;
            Ok(Fetched::Path(path))
        });
    }

    pub(crate) fn load_sticker_packs(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async |_, account| {
            let packs = account.stickers.packs(&account, &account.http).await?;
            Ok(Fetched::Packs(packs))
        });
    }

    pub(crate) fn load_stickers(
        &self,
        request: RequestId,
        account: &AccountId,
        choice: StickerChoice,
    ) {
        self.start_job(request, account, async move |_, account| {
            let stickers = account
                .stickers
                .choose(&account, &account.http, choice)
                .await?;
            Ok(Fetched::Stickers(stickers))
        });
    }

    pub(crate) fn search(
        &self,
        request: RequestId,
        account: &AccountId,
        words: &str,
        within: Option<&ConversationId>,
    ) {
        let (words, within) = (words.to_owned(), within.cloned());
        self.start_job(request, account, async move |_, account| {
            let store = account.store().ok_or(ErrorCode::Unavailable)?;
            let hits = store.search(&words, within.as_ref(), HITS).await;
            Ok(Fetched::Hits(hits.map_err(|_| ErrorCode::Internal)?))
        });
    }

    pub(crate) fn load_shared(
        &self,
        request: RequestId,
        account: &AccountId,
        id: &ConversationId,
        what: im_store::Shared,
        limit: usize,
    ) {
        let id = id.clone();
        self.start_job(request, account, async move |_, account| {
            let store = account.store().ok_or(ErrorCode::Unavailable)?;
            let rows = store.shared(&id, what, limit).await;
            let rows = rows.map_err(|_| ErrorCode::Internal)?;
            let rows = Arc::new(account.with_shelf(&store, &id, what, limit, rows).await);
            Ok(Fetched::Shared(Arc::unwrap_or_clone(
                account.with_own_names_in(rows),
            )))
        });
    }

    pub(crate) fn measure_pictures(&self, request: RequestId, account: &AccountId) {
        self.start_job(request, account, async |_, account| {
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            Ok(Fetched::Size(media.size().await))
        });
    }

    pub(crate) fn clear_pictures(&self, request: RequestId, account: &AccountId) {
        self.with_account(request, account, async |_, account| {
            let media = account.media().ok_or(ErrorCode::Unavailable)?;
            media.clear().await;
            Ok(())
        });
    }

    pub(crate) fn fetch_ahead(&self, account: &AccountId, ahead: bool) {
        self.shared.gates.fetch_ahead(account, ahead);
    }

    pub(crate) fn limit_pictures(&self, bytes: u64) {
        let is_less = self.shared.gates.limit(bytes);
        let Some(runtime) = self.runtime.as_ref().filter(|_| is_less) else {
            return;
        };
        for account in &*lock(&self.shared.accounts) {
            if let Some(media) = account.media() {
                runtime.spawn(media.trim());
            }
        }
    }

    pub(crate) fn take_result(&self, request: RequestId) -> Option<Fetched> {
        let mut jobs = lock(&self.shared.jobs);
        jobs.get(&request)?.result.as_ref()?;
        jobs.remove(&request)?.result
    }

    pub(crate) fn progress(&self, request: RequestId) -> Option<(u64, u64)> {
        Some(lock(&self.shared.jobs).get(&request)?.progress)
    }

    pub(crate) fn cancel(&self, request: RequestId) {
        if let Some(job) = lock(&self.shared.jobs).remove(&request) {
            job.cancel.cancel();
        }
    }

    fn start_job<F>(
        &self,
        request: RequestId,
        account: &AccountId,
        run: impl FnOnce(Arc<Shared>, Arc<Account>) -> F,
    ) where
        F: Future<Output = Result<Fetched, ErrorCode>> + Send + 'static,
    {
        let Some(account) = self.shared.find(account) else {
            return self.shared.done(request, Err(ErrorCode::NotFound));
        };
        self.start_common_job(request, move |shared| run(shared, account));
    }

    /// One that belongs to no account.
    fn start_common_job<F>(&self, request: RequestId, run: impl FnOnce(Arc<Shared>) -> F)
    where
        F: Future<Output = Result<Fetched, ErrorCode>> + Send + 'static,
    {
        let cancel = CancellationToken::new();
        let job = Job {
            cancel: cancel.clone(),
            progress: (0, 0),
            result: None,
        };
        lock(&self.shared.jobs).insert(request, job);
        let shared = self.shared.clone();
        let work = run(shared.clone());
        self.spawn(async move {
            let Some(result) = cancel.run_until_cancelled(work).await else {
                return;
            };
            shared.finish_job(request, result);
        });
    }

    fn with_account<F>(
        &self,
        request: RequestId,
        account: &AccountId,
        run: impl FnOnce(Arc<Shared>, Arc<Account>) -> F,
    ) where
        F: Future<Output = Result<(), ErrorCode>> + Send + 'static,
    {
        let shared = self.shared.clone();
        match shared.find(account) {
            None => shared.done(request, Err(ErrorCode::NotFound)),
            Some(account) => {
                let work = run(shared.clone(), account);
                self.spawn(async move { shared.done(request, work.await) });
            }
        }
    }

    fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) {
        if let Some(runtime) = &self.runtime {
            runtime.spawn(work);
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let Some(runtime) = self.runtime.take() else {
            return;
        };
        lock(&self.shared.logins)
            .drain()
            .for_each(|(_, login)| login.cancel.cancel());
        let accounts = std::mem::take(&mut *lock(&self.shared.accounts));
        runtime.block_on(async {
            self.shared.calls.end_for(None).await;
            let _guard = self.shared.changing.lock().await;
            let stopping: Vec<_> = accounts
                .into_iter()
                .map(|account| {
                    tokio::spawn(async move {
                        account.stop().await;
                        account.close_store().await;
                    })
                })
                .collect();
            for account in stopping {
                let _ = account.await;
            }
        });
        runtime.shutdown_timeout(Duration::from_secs(1));
    }
}

impl Shared {
    fn find(&self, id: &AccountId) -> Option<Arc<Account>> {
        lock(&self.accounts)
            .iter()
            .find(|account| account.id == *id)
            .cloned()
    }

    /// Our own name, as it is now.
    async fn rename(self: &Arc<Self>, account: &Account, uid: &str, name: &str) {
        if name.is_empty() || account.info().display_name == name {
            return;
        }
        account.set_name(name);
        self.changes.mark(Change::Accounts);
        let (shared, id) = (self.clone(), account.id);
        let (uid, name) = (uid.to_owned(), name.to_owned());
        // If this fails, the name is learned again the next time.
        let _ = spawn_blocking(move || lock(&shared.registry).put(id, &uid, &name)).await;
    }

    fn account(&self, id: AccountId, name: String) -> Arc<Account> {
        let folder = self.config.data_dir.join("accounts").join(id.to_string());
        let vault = Vault::new(&folder, id, self.config.secrets.clone());
        let tools = Tools {
            http: self.config.http.clone(),
            changes: self.changes.clone(),
            view: self.view.clone(),
            gates: self.gates.clone(),
            calls: self.calls.clone(),
        };
        Account::new(id, folder, name, vault, tools)
    }

    fn progressed(&self, request: RequestId, done: u64, all: u64) {
        if let Some(job) = lock(&self.jobs).get_mut(&request) {
            job.progress = (done, all);
        }
        self.changes.mark(Change::Progress(request));
    }

    fn finish_job(&self, request: RequestId, result: Result<Fetched, ErrorCode>) {
        let result = {
            let mut jobs = lock(&self.jobs);
            // Given up in the last moment.
            let Some(job) = jobs.get_mut(&request) else {
                return;
            };
            match result {
                Ok(fetched) => {
                    job.result = Some(fetched);
                    Ok(())
                }
                Err(error) => {
                    jobs.remove(&request);
                    Err(error)
                }
            }
        };
        self.changes.mark(Change::CommandDone { request, result });
    }

    /// Goes through the view, so that whatever the command changed there is visible first.
    async fn restore(&self, account: Arc<Account>) {
        account.restore().await;
        self.show_wanted();
    }

    /// Shows what was asked for, unless the data of the account is still being opened.
    fn show_wanted(&self) {
        // Held until the order is given, so that orders keep their sequence.
        let mut waiting = lock(&self.wanted);
        let Some(wanted) = waiting.as_ref() else {
            return;
        };
        let account = self.find(&wanted.account);
        let store = account.as_ref().and_then(|account| account.store());
        let opening = account
            .as_ref()
            .is_some_and(|account| account.info().status == AccountStatus::Connecting);
        if store.is_none() && opening {
            return;
        }
        let Some(wanted) = waiting.take() else {
            return;
        };
        match store {
            Some(store) => self.view.page(
                wanted.request,
                wanted.account,
                wanted.conversation,
                store,
                wanted.paging,
            ),
            None if account.is_some() => self.done(wanted.request, Err(ErrorCode::Internal)),
            None => self.done(wanted.request, Err(ErrorCode::NotFound)),
        }
    }

    async fn delete_account(self: Arc<Self>, account: Arc<Account>) -> Result<(), ErrorCode> {
        let _guard = self.changing.lock().await;
        account.stop().await;
        account.set_status(AccountStatus::Expired);
        let (all, removed) = (self.clone(), account.clone());
        let deleted = spawn_blocking(move || {
            // In this order a failure at any point leaves an account that is signed out and
            // can be deleted again, never one that comes back by itself.
            let failed = ErrorCode::Unavailable;
            removed.vault.forget_session().map_err(|_| failed)?;
            removed.vault.delete_keys().map_err(|_| failed)?;
            lock(&all.registry).remove(removed.id).map_err(|_| failed)
        });
        let result = deleted.await.unwrap_or(Err(ErrorCode::Internal));
        if result.is_err() {
            account.refresh_shown().await;
            return result;
        }
        self.view.forget(account.id);
        account.close_store().await;
        // Without its key the data is unreadable, even if a file cannot be removed.
        let folder = account.folder.clone();
        let _ = spawn_blocking(move || std::fs::remove_dir_all(folder)).await;
        lock(&self.accounts).retain(|other| other.id != account.id);
        self.changes.mark(Change::Accounts);
        result
    }

    /// Blocks.
    fn knock(&self, knock: &Knock) -> Result<(), ErrorCode> {
        let passcode = Passcode::new(self.config.secrets.clone());
        let unavailable = |_| ErrorCode::Unavailable;
        self.door.remember(|| passcode.tries().ok().flatten());
        let code = match knock {
            Knock::Look => {
                let is_set = passcode.is_set().map_err(unavailable)?;
                return is_set.then_some(()).ok_or(ErrorCode::NotFound);
            }
            Knock::Open(code) | Knock::Change(code, _) => code,
        };
        if !self.door.wait().is_zero() {
            return Err(ErrorCode::RateLimited);
        }
        let right = passcode.check(code).map_err(unavailable)?;
        let tries = self.door.tried(right);
        let kept = passcode.keep_tries(tries.as_deref());
        // Whoever knows the code comes in, even if that cannot be kept.
        if !right {
            return Err(kept.map_or_else(unavailable, |()| ErrorCode::Rejected));
        }
        match knock {
            Knock::Change(_, fresh) if fresh.is_empty() => passcode.remove().map_err(unavailable),
            Knock::Change(_, fresh) => passcode.set(fresh).map_err(unavailable),
            _ => Ok(()),
        }
    }

    fn done(&self, request: RequestId, result: Result<(), ErrorCode>) {
        self.view.answer(request, result);
    }

    /// For commands that are answered elsewhere if they succeed.
    fn failed(&self, request: RequestId, result: Result<(), ErrorCode>) {
        if result.is_err() {
            self.done(request, result);
        }
    }

    async fn log_in(
        self: Arc<Self>,
        id: LoginId,
        method: Method,
        renew: Option<AccountId>,
        answers: UnboundedReceiver<String>,
        cancel: CancellationToken,
    ) {
        let profile = self.config.profile.clone();
        let known = renew.and_then(|account| self.find(&account));
        let identity = match known.clone() {
            // The file of an account that has signed out is gone, and its identity with it.
            Some(account) => match spawn_blocking(move || account.vault.load()).await {
                Ok(Ok(Some(session))) => session.identity,
                _ => new_identity(&profile.user_agent),
            },
            None => new_identity(&profile.user_agent),
        };
        let (sender, mut states) = watch::channel(LoginState::Requesting);
        let config = &self.config;
        let (http, stop) = (&config.http, cancel.clone());
        let attempt = async {
            match &method {
                Method::Code => {
                    let auth = config.auth_url.clone();
                    login_with_qr(http, auth, profile, identity, sender, stop).await
                }
                Method::Password(who) => {
                    let auth = config.auth_url.clone();
                    login_with_password(http, auth, profile, identity, who, sender, answers, stop)
                        .await
                }
                Method::Forgotten(who) => {
                    let auth = config.auth_url.clone();
                    reset_password(http, auth, profile, identity, who, sender, answers, stop).await
                }
            }
        };
        let follow = async {
            while states.changed().await.is_ok() {
                let state = states.borrow_and_update().clone();
                // "Authorized" is announced below, once the account can be used.
                if state != LoginState::Authorized {
                    self.set_login(id, state);
                }
            }
        };
        let (Ok(session), ()) = tokio::join!(attempt, follow) else {
            return;
        };
        if cancel.is_cancelled() {
            return;
        }
        let result = self.adopt(session, renew).await;
        if let (Ok(account), Some(login)) = (&result, lock(&self.logins).get_mut(&id)) {
            login.account = Some(*account);
        }
        self.set_login(
            id,
            result.map_or_else(LoginState::Failed, |_| LoginState::Authorized),
        );
    }

    fn set_login(&self, id: LoginId, state: LoginState) {
        // A cancelled login is no longer in the list.
        if let Some(login) = lock(&self.logins).get_mut(&id) {
            login.state = state;
            self.changes.mark(Change::Login(id));
        }
    }

    /// Gives the session to its account, which may be new.
    async fn adopt(
        self: &Arc<Self>,
        session: AuthorizedSession,
        renew: Option<AccountId>,
    ) -> Result<AccountId, ErrorCode> {
        let _guard = self.changing.lock().await;
        let known = lock(&self.registry).find(&session.remote_uid);
        if renew.is_some() && renew != known {
            return Err(ErrorCode::WrongAccount);
        }
        let existing = known.and_then(|id| self.find(&id));
        let is_new = existing.is_none();
        let account = match existing {
            Some(account) => {
                account.stop().await;
                account
            }
            None => self.account(
                known.unwrap_or_else(AccountId::random),
                session.display_name.clone(),
            ),
        };
        account.open_store().await?;
        account.set_name(&session.display_name);

        let (shared, saving) = (self.clone(), account.clone());
        let saved = spawn_blocking(move || {
            saving
                .vault
                .save(&session)
                .map_err(|_| ErrorCode::Internal)?;
            lock(&shared.registry)
                .put(saving.id, &session.remote_uid, &session.display_name)
                .map_err(|_| ErrorCode::Internal)?;
            Ok(session)
        });
        let session = saved.await.unwrap_or(Err(ErrorCode::Internal))?;
        if is_new {
            lock(&self.accounts).push(account.clone());
        }
        account.run(session, false);
        self.changes.mark(Change::Accounts);
        Ok(account.id)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `album` names the pictures among them, if there are several.
/// Size and length of a film, and the address of its first picture on this machine. `None` for
/// anything else, also for films of kinds that cannot be read: they go as files.
async fn first_picture(account: &Account, file: &LocalFile) -> Option<Attachment> {
    let ending = file.path.extension()?.to_ascii_lowercase();
    let known = ["mp4", "m4v", "mov"].iter().any(|kind| ending == *kind);
    if !known || file.size > LARGEST_FILM {
        return None;
    }
    let path = file.path.clone();
    let looked = spawn_blocking(move || {
        let FilmFacts { duration_ms, first } = FilmFacts::of(std::fs::read(path).ok()?).ok()?;
        let (width, height) = (first.width, first.height);
        let picture = Picture {
            width,
            height,
            pixels: first.pixels,
        };
        let jpeg = im_media::to_jpeg(picture, FIRST_PICTURE).ok()?;
        Some((duration_ms, width, height, jpeg))
    });
    let (duration_ms, width, height, jpeg) = looked.await.ok()??;
    let thumb = format!("{RECORDING}:{}", account.next_number());
    account.media()?.keep(thumb.clone(), jpeg).await.ok()?;
    Some(Attachment {
        thumb,
        width,
        height,
        duration_ms,
        ..Attachment::default()
    })
}

fn messages_with(
    files: Vec<(LocalFile, Option<Attachment>)>,
    words: &str,
    album: u64,
) -> Vec<Content> {
    let count = files
        .iter()
        .filter(|(file, _)| file.picture.is_some())
        .count() as u32;
    let alone = files.len() == 1;
    let words = words.trim();
    let together = alone && (count == 1 || files[0].1.is_some());
    let mut place = 0;
    let mut messages: Vec<_> = files
        .into_iter()
        .filter_map(|(file, film)| {
            let is_film = film.is_some();
            let mut attachment = Attachment {
                url: Url::from_file_path(&file.path).ok()?.into(),
                name: file.name.clone(),
                size: file.size,
                ..film.unwrap_or_default()
            };
            let caption = if together {
                words.to_owned()
            } else {
                String::new()
            };
            if is_film {
                return Some(Content {
                    kind: MessageKind::Video,
                    body: caption,
                    attachment: Some(attachment),
                    ..Content::default()
                });
            }
            let Some((width, height)) = file.picture else {
                return Some(Content {
                    kind: MessageKind::File,
                    body: file.name,
                    attachment: Some(attachment),
                    ..Content::default()
                });
            };
            (attachment.width, attachment.height) = (width, height);
            if count > 1 {
                attachment.album = album.to_string();
                attachment.album_place = place;
                attachment.album_count = count;
                place += 1;
            }
            Some(Content {
                kind: MessageKind::Photo,
                body: caption,
                attachment: Some(attachment),
                ..Content::default()
            })
        })
        .collect();
    if !together && !words.is_empty() {
        messages.push(Content {
            body: words.to_owned(),
            ..Content::default()
        });
    }
    messages
}
