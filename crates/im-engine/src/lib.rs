//! Connects the feature modules and presents them to the interface.

mod account;
mod backup;
mod bell;
mod calls;
mod changes;
mod demo;
mod door;
mod eyes;
mod faces;
mod history;
mod live;
mod logbook;
mod media;
mod moving;
mod reel;
mod registry;
mod shelves;
mod sight;
mod stickers;
mod studio;
mod tape;
mod view;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use im_auth::{SecretStore, best_secret_store};
pub use im_chat::sticker_url;
use im_model::{
    AccountId, Attachment, Contact, Content, ConversationId, ConversationSummary, ErrorCode, Gif,
    GifTopic, Label, LinkPreview, Mention, MessageKind, MessageRow, PinKind, QuickMessage,
    StickerId, StickerPack, Style,
};
use im_transport::{HttpClient, SessionProfile};
use url::Url;

pub use account::{AccountInfo, AccountStatus};
pub use calls::{CallEnd, CallPartner, CallRoom, CallState, CallStep, Showing};
pub use changes::{Change, ChangeSet, LoginId, RequestId, Waker};
use demo::DemoSource;
pub use im_auth::{AccountSettings, FileSecrets, LoginState, PhoneLogin};
pub use im_chat::{BankCard, TransferStep};
use im_codec::View;
pub use im_codec::{
    DeviceKind, DeviceName, Film, FilmPicture, FilmState, Output, PlayerState, RecorderState,
    ScreenPlace, choose_device,
};
pub use im_contacts::{FriendAct, GroupAct, LabelChange, OwnChange, OwnPicture};
pub use im_media::{Frame, Picture};
pub use im_model::{
    BoardItem, FriendRequest, FriendRequests, GroupInfo, GroupSetting, Invitation, Later, Member,
    Note, Person, Pin, Poll, PollOption, PollRules, Reminder, Repeat, Role,
};
pub use im_ocr::Word;
pub use im_store::Shared;
pub use im_update::{OpenH264File, Release, Updates};
pub use live::BoardAct;
use live::{Fetched, Knock, Live, Method, Pinning, Quick, Reminding};
pub use logbook::{LogLimits, keep_log, limit_log};
pub use stickers::StickerChoice;
pub use studio::NotShown;
pub use tape::Taping;

/// Also after a panic of somebody who held it: what is inside is whole at every step.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Messages added by one load.
pub const PAGE_SIZE: usize = 50;
/// Of the name of a label.
const LABEL_LENGTH: usize = 40;
/// Messages of one conversation held in memory at a time.
pub const WINDOW_MAX: usize = 200;

pub struct EngineConfig {
    pub data_dir: PathBuf,
    pub auth_url: Url,
    pub profile: SessionProfile,
    pub secrets: Arc<dyn SecretStore>,
    pub http: HttpClient,
    /// Where voice messages are heard and recorded.
    pub sound: Output,
    /// Where newer versions are.
    pub updates: Updates,
    /// What makes our own picture in a call into H.264, if there is one for this computer.
    pub openh264: Option<OpenH264File>,
    /// For tests: where every packet of a call goes, whatever relay it is meant for.
    pub relay: Option<std::net::SocketAddr>,
}

impl EngineConfig {
    /// For real use. `service` names the application in the system's key store. The second part
    /// tells that this system has none, so that keys are kept in a file instead.
    ///
    /// # Panics
    /// If the system's TLS certificates cannot be loaded.
    pub fn standard(data_dir: &Path, service: &str) -> (Self, bool) {
        let url = |text| Url::parse(text).expect("a constant address");
        let (secrets, in_file) = best_secret_store(service, data_dir);
        let profile = SessionProfile::default();
        let config = Self {
            data_dir: data_dir.into(),
            auth_url: url("https://wpa.chat.zalo.me/"),
            http: HttpClient::new(&profile.user_agent),
            profile,
            secrets,
            sound: Output::Loudspeaker,
            updates: Updates::new(service),
            openh264: OpenH264File::of_cisco(),
            relay: None,
        };
        (config, in_file)
    }
}

/// Every method returns at once. Commands answer with a [`Change::CommandDone`].
///
/// Dropping the engine disconnects all accounts and may take a few seconds.
pub struct Engine {
    changes: Arc<ChangeSet>,
    next_request: AtomicU64,
    source: Source,
}

enum Source {
    Demo(DemoSource),
    Live(Live),
}

/// Which part of a conversation to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Paging {
    Newest,
    /// The message with this local id, and its neighbours.
    Around(i64),
    Older,
    Newer,
}

impl Engine {
    /// Starts with the accounts saved earlier. They appear at once and connect in the background.
    pub fn new(config: EngineConfig, waker: Arc<dyn Waker>) -> Result<Self, ErrorCode> {
        let changes = Arc::new(ChangeSet::new(waker));
        let live = Live::start(config, changes.clone())?;
        Ok(Self {
            changes,
            next_request: AtomicU64::new(1),
            source: Source::Live(live),
        })
    }

    /// An engine that serves generated conversations and never touches the network.
    pub fn demo(waker: Arc<dyn Waker>, conversations: usize, messages: usize) -> Self {
        Self {
            changes: Arc::new(ChangeSet::new(waker)),
            next_request: AtomicU64::new(1),
            source: Source::Demo(DemoSource::new(conversations, messages)),
        }
    }

    pub fn accounts(&self) -> Vec<AccountId> {
        self.account_infos().iter().map(|info| info.id).collect()
    }

    pub fn account_infos(&self) -> Vec<AccountInfo> {
        match &self.source {
            Source::Demo(demo) => vec![AccountInfo {
                id: demo.account(),
                person: String::new(),
                display_name: "Demo".into(),
                avatar: String::new(),
                status: AccountStatus::Online,
                unread: 0,
                complete: true,
            }],
            Source::Live(live) => live.account_infos(),
        }
    }

    /// Pinned ones first, then the newest.
    pub fn conversations(&self, account: &AccountId) -> Arc<Vec<ConversationSummary>> {
        match &self.source {
            Source::Demo(demo) => demo.conversations(account),
            Source::Live(live) => live.conversations(account),
        }
    }

    /// In the order in which the user has put them. Changes together with the conversations.
    pub fn labels(&self, account: &AccountId) -> Arc<Vec<Label>> {
        self.live()
            .map(|live| live.labels(account))
            .unwrap_or_default()
    }

    /// Everyone the account can write to, sorted by name.
    pub fn contacts(&self, account: &AccountId) -> Arc<Vec<Contact>> {
        match &self.source {
            Source::Demo(demo) => demo.contacts(account),
            Source::Live(live) => live.contacts(account),
        }
    }

    /// Starts over at the newest messages, also when the conversation is already open. Success
    /// always announces the messages, because whoever opens a conversation has none yet.
    pub fn open_conversation(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        self.page(account, id, Paging::Newest)
    }

    /// Past [`WINDOW_MAX`] the newest messages leave the window.
    pub fn load_older(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        self.page(account, id, Paging::Older)
    }

    /// Past [`WINDOW_MAX`] the oldest messages leave the window.
    pub fn load_newer(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        self.page(account, id, Paging::Newer)
    }

    /// Like [`Self::open_conversation`], but at a certain message.
    pub fn open_at(&self, account: &AccountId, id: &ConversationId, local_id: i64) -> RequestId {
        self.page(account, id, Paging::Around(local_id))
    }

    /// Looks for messages with these words, in one conversation or in all. Collect them with
    /// [`Self::take_hits`].
    pub fn search(
        &self,
        account: &AccountId,
        words: &str,
        within: Option<&ConversationId>,
    ) -> RequestId {
        self.command(|live, request| live.search(request, account, words, within))
    }

    /// Pictures, files or links of a conversation, the newest first. Collect them with [`Self::take_shared`]. Files and links
    /// of a group that only the service has come with a negative local id: if it still has to be asked, the
    /// conversation is told to have changed as soon as they are there.
    pub fn load_shared(
        &self,
        account: &AccountId,
        id: &ConversationId,
        what: Shared,
        limit: usize,
    ) -> RequestId {
        self.command(|live, request| live.load_shared(request, account, id, what, limit))
    }

    pub fn take_shared(&self, request: RequestId) -> Option<Vec<MessageRow>> {
        match self.live()?.take_result(request)? {
            Fetched::Shared(rows) => Some(rows),
            _ => None,
        }
    }

    pub fn take_hits(&self, request: RequestId) -> Option<Vec<(ConversationId, MessageRow)>> {
        match self.live()?.take_result(request)? {
            Fetched::Hits(hits) => Some(hits),
            _ => None,
        }
    }

    /// Oldest first. Empty unless this is an open conversation.
    pub fn message_window(&self, account: &AccountId, id: &ConversationId) -> Arc<Vec<MessageRow>> {
        match &self.source {
            Source::Demo(demo) => demo.message_window(account, id),
            Source::Live(live) => live.message_window(account, id),
        }
    }

    /// Shows a code to scan. `renew` is an account whose session has ended: it signs in again as
    /// the same computer, and only its owner is accepted.
    pub fn start_login(&self, renew: Option<&AccountId>) -> LoginId {
        self.log_in(Method::Code, renew)
    }

    /// Like [`Self::start_login`], without a code.
    pub fn start_password_login(&self, who: PhoneLogin, renew: Option<&AccountId>) -> LoginId {
        self.log_in(Method::Password(who), renew)
    }

    /// Sets a new password for whoever has this number, and signs in with it. What is typed after [`LoginState::Code`] and
    /// [`LoginState::NewPassword`] goes to [`Self::answer_login`].
    pub fn start_password_reset(&self, phone: &str, renew: Option<&AccountId>) -> LoginId {
        let who = PhoneLogin::new(phone, String::new());
        self.log_in(Method::Forgotten(who), renew)
    }

    fn log_in(&self, method: Method, renew: Option<&AccountId>) -> LoginId {
        let id = self.next_request();
        if let Some(live) = self.live() {
            live.start_login(id, method, renew.copied());
        }
        id
    }

    /// The letters that a person has read in the picture of [`LoginState::Letters`], or nothing for another picture.
    /// Also what else the state of a login asks for.
    pub fn answer_login(&self, id: LoginId, letters: String) {
        if let Some(live) = self.live() {
            live.answer_login(id, letters);
        }
    }

    /// `None` once cancelled, and for unknown logins.
    pub fn login_state(&self, id: LoginId) -> Option<LoginState> {
        self.live()?.login_state(id)
    }

    pub fn cancel_login(&self, id: LoginId) {
        if let Some(live) = self.live() {
            live.cancel_login(id);
        }
    }

    /// Answers once the message is in the conversation. Its state then tells how sending went.
    /// `reply_to` is the local id of a message in the same conversation.
    pub fn send_text(
        &self,
        account: &AccountId,
        to: &ConversationId,
        text: String,
        reply_to: Option<i64>,
        mentions: Vec<Mention>,
    ) -> RequestId {
        self.send_styled(account, to, text, reply_to, mentions, vec![])
    }

    /// Like [`Self::send_text`], with parts of it looking different.
    pub fn send_styled(
        &self,
        account: &AccountId,
        to: &ConversationId,
        text: String,
        reply_to: Option<i64>,
        mentions: Vec<Mention>,
        styles: Vec<Style>,
    ) -> RequestId {
        if text.trim().is_empty() {
            return self.reject(ErrorCode::Rejected);
        }
        let content = Content {
            body: text,
            mentions,
            styles,
            ..Content::default()
        };
        self.command(|live, request| live.send(request, account, to, content, reply_to))
    }

    /// Like [`Self::send_text`], with what is behind a link in it.
    pub fn send_link(
        &self,
        account: &AccountId,
        to: &ConversationId,
        text: String,
        mentions: Vec<Mention>,
        page: LinkPreview,
    ) -> RequestId {
        if text.trim().is_empty() || page.url.is_empty() {
            return self.reject(ErrorCode::Rejected);
        }
        let content = Content {
            kind: MessageKind::Link,
            body: text,
            mentions,
            attachment: Some(Attachment {
                url: page.url,
                name: page.title,
                thumb: page.picture,
                ..Attachment::default()
            }),
            ..Content::default()
        };
        self.command(|live, request| live.send(request, account, to, content, None))
    }

    /// Like [`Self::send_styled`], but at that time. It is only sent while the application runs and is connected. If
    /// that is not so within some minutes, it waits for a decision.
    pub fn send_later(
        &self,
        account: &AccountId,
        to: &ConversationId,
        text: String,
        mentions: Vec<Mention>,
        styles: Vec<Style>,
        due_ms: i64,
    ) -> RequestId {
        if text.trim().is_empty() {
            return self.reject(ErrorCode::Rejected);
        }
        let content = Content {
            body: text,
            mentions,
            styles,
            ..Content::default()
        };
        self.command(|live, request| live.send_later(request, account, to, content, due_ms))
    }

    /// Collect them with [`Self::take_later`]. `Change::Later` tells when it is time to ask again.
    pub fn load_later(&self, account: &AccountId, to: &ConversationId) -> RequestId {
        self.command(|live, request| live.load_later(request, account, to))
    }

    /// The next one first.
    pub fn take_later(&self, request: RequestId) -> Option<Vec<Later>> {
        match self.live()?.take_result(request)? {
            Fetched::Later(later) => Some(later),
            _ => None,
        }
    }

    pub fn send_later_now(&self, account: &AccountId, id: i64) -> RequestId {
        self.command(|live, request| live.decide_later(request, account, id, true))
    }

    pub fn remove_later(&self, account: &AccountId, id: i64) -> RequestId {
        self.command(|live, request| live.decide_later(request, account, id, false))
    }

    /// Sends files from this machine, pictures among them as pictures, together with some words if
    /// there are any. Refused as a whole if one of them cannot be sent. Answers once all are in the
    /// conversation.
    pub fn send_files(
        &self,
        account: &AccountId,
        to: &ConversationId,
        paths: Vec<PathBuf>,
        words: String,
    ) -> RequestId {
        self.command(|live, request| live.send_files(request, account, to, paths, words))
    }

    /// How much of a message's file has been handed over, and how much there is.
    pub fn sending_progress(&self, account: &AccountId, local_id: i64) -> Option<(u64, u64)> {
        self.live()?.sending_progress(account, local_id)
    }

    /// Stops handing over a message's file. The message stays, as one that was not sent.
    pub fn cancel_sending(&self, account: &AccountId, local_id: i64) {
        if let Some(live) = self.live() {
            live.cancel_sending(account, local_id);
        }
    }

    /// Loads the names of all sticker packs, to be collected with [`Self::take_sticker_packs`].
    pub fn load_sticker_packs(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.load_sticker_packs(request, account))
    }

    pub fn take_sticker_packs(&self, request: RequestId) -> Option<Vec<StickerPack>> {
        match self.live()?.take_result(request)? {
            Fetched::Packs(packs) => Some(packs),
            _ => None,
        }
    }

    /// Loads a choice of stickers, to be collected with [`Self::take_stickers`].
    pub fn load_stickers(&self, account: &AccountId, choice: StickerChoice) -> RequestId {
        self.command(|live, request| live.load_stickers(request, account, choice))
    }

    pub fn take_stickers(&self, request: RequestId) -> Option<Vec<StickerId>> {
        match self.live()?.take_result(request)? {
            Fetched::Stickers(stickers) => Some(stickers),
            _ => None,
        }
    }

    /// Answers like [`Self::send_text`].
    pub fn send_sticker(
        &self,
        account: &AccountId,
        to: &ConversationId,
        sticker: StickerId,
    ) -> RequestId {
        let content = Content {
            kind: MessageKind::Sticker,
            attachment: Some(Attachment {
                url: sticker_url(sticker.id),
                sticker: Some(sticker),
                ..Attachment::default()
            }),
            ..Content::default()
        };
        self.command(|live, request| live.send(request, account, to, content, None))
    }

    /// Has the service translate a message, or only `part` of it unless that is empty, into the language with this code. Nothing of it is kept. Collect it
    /// with [`Self::take_translation`]. Fails with `Rejected` in encrypted conversations.
    pub fn translate(
        &self,
        account: &AccountId,
        local_id: i64,
        part: &str,
        into: &str,
    ) -> RequestId {
        self.command(|live, request| {
            live.translate(request, account, local_id, part.to_owned(), into.to_owned())
        })
    }

    pub fn take_translation(&self, request: RequestId) -> Option<String> {
        match self.live()?.take_result(request)? {
            Fetched::Translation(text) => Some(text),
            _ => None,
        }
    }

    /// Moving pictures for these words, or the popular ones if there are none, after the first `from`.
    /// Collect them with [`Self::take_gifs`].
    pub fn load_gifs(&self, account: &AccountId, words: &str, from: usize) -> RequestId {
        self.command(|live, request| live.load_gifs(request, account, words.to_owned(), from))
    }

    /// And whether there are more.
    pub fn take_gifs(&self, request: RequestId) -> Option<(Vec<Gif>, bool)> {
        match self.live()?.take_result(request)? {
            Fetched::Gifs(gifs, more) => Some((gifs, more)),
            _ => None,
        }
    }

    /// Collect them with [`Self::take_gif_topics`].
    pub fn load_gif_topics(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.load_gif_topics(request, account))
    }

    pub fn take_gif_topics(&self, request: RequestId) -> Option<Vec<GifTopic>> {
        match self.live()?.take_result(request)? {
            Fetched::GifTopics(topics) => Some(topics),
            _ => None,
        }
    }

    /// Answers like [`Self::send_text`].
    pub fn send_gif(&self, account: &AccountId, to: &ConversationId, gif: Gif) -> RequestId {
        let content = Content {
            kind: MessageKind::Gif,
            attachment: Some(Attachment {
                url: gif.url,
                thumb: gif.preview,
                width: gif.width,
                height: gif.height,
                ..Attachment::default()
            }),
            ..Content::default()
        };
        self.command(|live, request| live.send(request, account, to, content, None))
    }

    /// Sends what messages say to others as well, in this order. Success means that it is in all of their
    /// conversations. Fails with `Rejected` if one of them cannot be passed on, and then none is.
    pub fn forward(
        &self,
        account: &AccountId,
        local_ids: Vec<i64>,
        to: Vec<ConversationId>,
    ) -> RequestId {
        self.command(|live, request| live.forward(request, account, local_ids, to))
    }

    /// Sends the contact card of a person that the account knows.
    pub fn send_contact(
        &self,
        account: &AccountId,
        to: &ConversationId,
        person: &str,
    ) -> RequestId {
        self.command(|live, request| live.send_contact(request, account, to, person))
    }

    /// Reacts to a message with one of the server's icons, or takes back all of our reactions to
    /// it if `icon` is empty.
    pub fn react(&self, account: &AccountId, local_id: i64, icon: &str) -> RequestId {
        self.command(|live, request| live.react(request, account, local_id, icon.into()))
    }

    /// Takes back our own messages for everyone. What they said stays here. Tries all of them, and fails
    /// if one could not be taken back.
    pub fn recall(&self, account: &AccountId, local_ids: Vec<i64>) -> RequestId {
        self.command(|live, request| live.recall(request, account, local_ids))
    }

    /// Removes messages from this account's devices. Others keep them. Tries all of them, as
    /// [`Self::recall`] does.
    pub fn hide(&self, account: &AccountId, local_ids: Vec<i64>) -> RequestId {
        self.command(|live, request| live.hide(request, account, local_ids))
    }

    /// Takes back [`Self::hide`] on this computer. Other devices do not get them back.
    pub fn bring_back(&self, account: &AccountId, local_ids: Vec<i64>) -> RequestId {
        self.command(|live, request| live.bring_back(request, account, local_ids))
    }

    /// Sends a message again that failed or whose result is unclear.
    pub fn retry_send(&self, account: &AccountId, local_id: i64) -> RequestId {
        self.command(|live, request| live.retry_send(request, account, local_id))
    }

    /// `tell` lets the others know that we have seen their messages.
    pub fn mark_read(&self, account: &AccountId, id: &ConversationId, tell: bool) -> RequestId {
        self.command(|live, request| live.mark_read(request, account, id, tell))
    }

    /// Keeps a conversation at the top, on every device.
    pub fn set_pinned(&self, account: &AccountId, id: &ConversationId, pinned: bool) -> RequestId {
        self.command(|live, request| live.set_pinned(request, account, id, pinned))
    }

    /// No notifications for so many seconds, for ever if negative, or from now on again if 0.
    pub fn mute(&self, account: &AccountId, id: &ConversationId, seconds: i64) -> RequestId {
        self.command(|live, request| live.mute(request, account, id, seconds))
    }

    /// Instead of the label it had, or none.
    pub fn set_label(
        &self,
        account: &AccountId,
        id: &ConversationId,
        label: Option<i64>,
    ) -> RequestId {
        self.command(|live, request| live.set_label(request, account, id, label))
    }

    /// Looks for someone by their whole phone number. The server counts such questions. Collect with
    /// [`Self::take_person`].
    pub fn find_person(&self, account: &AccountId, phone: &str) -> RequestId {
        self.command(|live, request| live.find_person(request, account, phone))
    }

    /// Like [`Self::load_person`], but only what one question tells: no groups and no large picture.
    pub fn load_profile(&self, account: &AccountId, id: &str) -> RequestId {
        self.command(|live, request| live.load_profile(request, account, id))
    }

    pub fn load_person(&self, account: &AccountId, id: &str) -> RequestId {
        self.command(|live, request| live.load_person(request, account, id))
    }

    /// What others see of us, to be collected with [`Self::take_person`].
    /// Those that we show or have shown others, the present one first. Collect them with [`Self::take_my_pictures`].
    pub fn load_my_pictures(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.load_my_pictures(request, account))
    }

    pub fn take_my_pictures(&self, request: RequestId) -> Option<Vec<OwnPicture>> {
        match self.live()?.take_result(request)? {
            Fetched::OwnPictures(pictures) => Some(pictures),
            _ => None,
        }
    }

    pub fn load_me(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.load_me(request, account))
    }

    /// Afterwards [`Self::take_person`] has what others see from then on. Fails with `Rejected` if the
    /// server does not want it like that.
    pub fn change_me(&self, account: &AccountId, change: OwnChange) -> RequestId {
        self.command(|live, request| live.change_me(request, account, change))
    }

    /// The inner one is `None` if nobody can be found by that number.
    pub fn take_person(&self, request: RequestId) -> Option<Option<Person>> {
        match self.live()?.take_result(request)? {
            Fetched::Person(person) => Some(person),
            _ => None,
        }
    }

    /// `Change::Contacts` tells when it is time to ask again.
    pub fn load_friend_requests(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.load_friend_requests(request, account))
    }

    pub fn take_friend_requests(&self, request: RequestId) -> Option<FriendRequests> {
        match self.live()?.take_result(request)? {
            Fetched::Requests(requests) => Some(requests),
            _ => None,
        }
    }

    /// Friends whose messages we have refused. The service does not tell of others. Collect them with
    /// [`Self::take_members`].
    pub fn load_blocked(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.load_blocked(request, account))
    }

    /// Asks someone to become a friend, answers their request, and so on.
    pub fn befriend(&self, account: &AccountId, person: &str, act: FriendAct) -> RequestId {
        self.command(|live, request| live.befriend(request, account, person, act))
    }

    /// Who is in a group, and how it is set. `Change::Contacts` tells when it is time to ask again.
    pub fn load_group(&self, account: &AccountId, group: &str) -> RequestId {
        self.command(|live, request| live.load_group(request, account, group))
    }

    /// The group that a link leads to, to be collected with [`Self::take_group`].
    pub fn look_at_link(&self, account: &AccountId, link: &str) -> RequestId {
        self.command(|live, request| live.look_at_link(request, account, link))
    }

    pub fn take_group(&self, request: RequestId) -> Option<GroupInfo> {
        match self.live()?.take_result(request)? {
            Fetched::Group(group) => Some(*group),
            _ => None,
        }
    }

    /// `Partly` tells that some people were left out.
    pub fn group_act(&self, account: &AccountId, group: &str, act: GroupAct) -> RequestId {
        self.command(|live, request| live.group_act(request, account, group, act))
    }

    /// With friends of ours. [`Self::take_created`] tells its id.
    pub fn create_group(&self, account: &AccountId, name: &str, people: &[String]) -> RequestId {
        self.command(|live, request| live.create_group(request, account, name, people))
    }

    pub fn take_created(&self, request: RequestId) -> Option<ConversationId> {
        match self.live()?.take_result(request)? {
            Fetched::Created(id) => Some(id),
            _ => None,
        }
    }

    /// `Waiting` tells that someone in the group has to agree first.
    pub fn answer_invitation(&self, account: &AccountId, group: &str, yes: bool) -> RequestId {
        self.command(|live, request| live.answer_invitation(request, account, group, yes))
    }

    /// Into which groups others have invited us. Collect them with [`Self::take_invitations`].
    pub fn load_invitations(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.load_invitations(request, account))
    }

    pub fn take_invitations(&self, request: RequestId) -> Option<Vec<Invitation>> {
        match self.live()?.take_result(request)? {
            Fetched::Invitations(list) => Some(list),
            _ => None,
        }
    }

    /// Fails with `Waiting` if someone there has to agree first.
    pub fn join_group(&self, account: &AccountId, link: &str) -> RequestId {
        self.command(|live, request| live.join_group(request, account, link))
    }

    /// Creates, changes or removes a label, on every device. Fails with `Rejected` if its name is
    /// empty or too long, or its colour is none.
    pub fn change_label(&self, account: &AccountId, change: LabelChange) -> RequestId {
        let good = |name: &str, color: &str| {
            let hex = color.strip_prefix('#').unwrap_or_default();
            (1..=LABEL_LENGTH).contains(&name.trim().chars().count())
                && hex.len() == 6
                && hex.bytes().all(|b| b.is_ascii_hexdigit())
        };
        let is_good = match &change {
            LabelChange::Create { name, color } => good(name, color),
            LabelChange::Edit(label) => good(&label.name, &label.color),
            LabelChange::Remove(_) => true,
        };
        if !is_good {
            return self.reject(ErrorCode::Rejected);
        }
        self.command(|live, request| live.change_label(request, account, change))
    }

    /// Shows a conversation as unread on every device until it is opened.
    pub fn set_marked(&self, account: &AccountId, id: &ConversationId, marked: bool) -> RequestId {
        self.command(|live, request| live.set_marked(request, account, id, marked))
    }

    /// Hides a conversation on every device, or no longer. Fails with `NotFound` as long as there are no
    /// digits to find it again.
    pub fn set_hidden(&self, account: &AccountId, id: &ConversationId, hidden: bool) -> RequestId {
        self.command(|live, request| live.set_hidden(request, account, id, hidden))
    }

    /// Chooses the four digits that show what is hidden, on every device. Fails with `Rejected` if
    /// `old` are not the present ones, or `new` are not four digits.
    pub fn set_hidden_pin(&self, account: &AccountId, old: &str, new: &str) -> RequestId {
        self.command(|live, request| live.set_hidden_pin(request, account, old, new))
    }

    /// Whether the user has a box for conversations that matter less. `Change::Conversations` also tells when this is
    /// different.
    pub fn has_two_boxes(&self, account: &AccountId) -> bool {
        let account = self.live().and_then(|live| live.account(account));
        account.is_some_and(|account| account.has_two_boxes())
    }

    /// For all devices of the user.
    pub fn set_two_boxes(&self, account: &AccountId, on: bool) -> RequestId {
        self.command(|live, request| live.set_two_boxes(request, account, on))
    }

    /// Into the box for those that matter less, or out of it.
    pub fn set_aside(&self, account: &AccountId, id: &ConversationId, is_aside: bool) -> RequestId {
        self.command(|live, request| live.set_aside(request, account, id, is_aside))
    }

    pub fn has_hidden_pin(&self, account: &AccountId) -> bool {
        let account = self.live().and_then(|live| live.account(account));
        account.is_some_and(|account| account.has_hidden_pin())
    }

    /// Whether these are the digits that show what is hidden.
    pub fn opens_hidden(&self, account: &AccountId, digits: &str) -> bool {
        let account = self.live().and_then(|live| live.account(account));
        account.is_some_and(|account| account.opens_hidden(digits))
    }

    /// New messages in the conversation go away for everyone after so many ms, or stay if 0.
    pub fn set_lifetime(
        &self,
        account: &AccountId,
        id: &ConversationId,
        lifetime_ms: i64,
    ) -> RequestId {
        if lifetime_ms < 0 {
            return self.reject(ErrorCode::Rejected);
        }
        self.command(|live, request| live.set_lifetime(request, account, id, lifetime_ms))
    }

    /// Removes the messages of a conversation from this machine. The others and other devices
    /// keep theirs.
    pub fn clear_conversation(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        self.command(|live, request| live.clear_conversation(request, account, id))
    }

    /// Succeeds if a code is needed to open the interface, and fails with `NotFound` if not.
    pub fn has_passcode(&self) -> RequestId {
        self.command(|live, request| live.passcode(request, Knock::Look))
    }

    /// Fails with `Rejected` if it is the wrong one, and with `RateLimited` for as long as
    /// [`Self::passcode_wait`] says.
    pub fn check_passcode(&self, code: &str) -> RequestId {
        self.command(|live, request| live.passcode(request, Knock::Open(code.to_owned().into())))
    }

    /// Replaces the code, or takes it away if `fresh` is empty. Fails like
    /// [`Self::check_passcode`] if `old` is wrong.
    pub fn change_passcode(&self, old: &str, fresh: &str) -> RequestId {
        self.command(|live, request| {
            live.passcode(
                request,
                Knock::Change(old.to_owned().into(), fresh.to_owned().into()),
            );
        })
    }

    /// For someone who has forgotten the code: deletes the data of every account and then the
    /// code.
    pub fn forget_passcode(&self) -> RequestId {
        self.command(Live::forget_passcode)
    }

    pub fn passcode_wait(&self) -> Duration {
        self.live().map(Live::passcode_wait).unwrap_or_default()
    }

    /// Lets the others know that we are writing. Not to be called at every letter.
    pub fn tell_typing(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        self.command(|live, request| live.tell_typing(request, account, id))
    }

    /// Loads everyone in a group, to be collected with [`Self::take_members`].
    pub fn load_members(&self, account: &AccountId, group: &str) -> RequestId {
        self.command(|live, request| live.load_members(request, account, group))
    }

    /// When friends were here last, by their ids and in ms. Collect it with [`Self::take_presence`]. The service is not
    /// told anything about us by that.
    pub fn load_presence(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.load_presence(request, account))
    }

    pub fn take_presence(&self, request: RequestId) -> Option<Vec<(String, i64)>> {
        match self.live()?.take_result(request)? {
            Fetched::Presence(seen) => Some(seen),
            _ => None,
        }
    }

    pub fn take_members(&self, request: RequestId) -> Option<Vec<Contact>> {
        match self.live()?.take_result(request)? {
            Fetched::Members(members) => Some(members),
            _ => None,
        }
    }

    /// What the service keeps about the account, for all of its devices. Collect it with
    /// [`Self::take_account_settings`].
    pub fn load_account_settings(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.account_settings(request, account, None))
    }

    /// By the name that the service gives it. Collect the settings as they are afterwards with
    /// [`Self::take_account_settings`].
    pub fn change_setting(&self, account: &AccountId, name: &str, value: i64) -> RequestId {
        let change = (name.to_owned(), value);
        self.command(|live, request| live.account_settings(request, account, Some(change)))
    }

    pub fn take_account_settings(&self, request: RequestId) -> Option<AccountSettings> {
        match self.live()?.take_result(request)? {
            Fetched::Settings(settings) => Some(settings),
            _ => None,
        }
    }

    /// What everyone in the conversation is reminded of. Collect them with [`Self::take_reminders`].
    /// Who of a group comes to what it is reminded of, and who does not, by their ids. Collect it with
    /// [`Self::take_reminder_answers`].
    pub fn load_reminder_answers(&self, account: &AccountId, id: &str) -> RequestId {
        self.command(|live, request| live.load_reminder_answers(request, account, id))
    }

    pub fn take_reminder_answers(&self, request: RequestId) -> Option<(Vec<String>, Vec<String>)> {
        match self.live()?.take_result(request)? {
            Fetched::Answers(come, stay_away) => Some((come, stay_away)),
            _ => None,
        }
    }

    pub fn load_reminders(&self, account: &AccountId, of: &ConversationId) -> RequestId {
        self.command(|live, request| live.reminders(request, account, of, Reminding::Look))
    }

    /// Everyone in the conversation hears of it. Collect the new list with
    /// [`Self::take_reminders`].
    pub fn create_reminder(
        &self,
        account: &AccountId,
        of: &ConversationId,
        title: &str,
        start_ms: i64,
        repeat: Repeat,
    ) -> RequestId {
        let what = Reminding::Create(title.into(), start_ms, repeat);
        self.command(|live, request| live.reminders(request, account, of, what))
    }

    /// Everyone in the conversation hears of it. Collect the new list with [`Self::take_reminders`].
    pub fn change_reminder(
        &self,
        account: &AccountId,
        of: &ConversationId,
        id: &str,
        title: &str,
        start_ms: i64,
        repeat: Repeat,
    ) -> RequestId {
        let what = Reminding::Change(id.into(), title.into(), start_ms, repeat);
        self.command(|live, request| live.reminders(request, account, of, what))
    }

    /// Tells a group whether we come. Collect the new list with [`Self::take_reminders`].
    pub fn answer_reminder(
        &self,
        account: &AccountId,
        of: &ConversationId,
        id: &str,
        comes: bool,
    ) -> RequestId {
        let what = Reminding::Answer(id.into(), comes);
        self.command(|live, request| live.reminders(request, account, of, what))
    }

    /// For everyone. Collect the new list with [`Self::take_reminders`].
    pub fn remove_reminder(&self, account: &AccountId, of: &ConversationId, id: &str) -> RequestId {
        let what = Reminding::Remove(id.into());
        self.command(|live, request| live.reminders(request, account, of, what))
    }

    /// The next one first.
    pub fn take_reminders(&self, request: RequestId) -> Option<Vec<Reminder>> {
        match self.live()?.take_result(request)? {
            Fetched::Reminders(reminders) => Some(reminders),
            _ => None,
        }
    }

    /// Messages that everyone in the conversation keeps in sight. Collect them with
    /// [`Self::take_pins`]. `Change::Reminders` tells when it is time to ask again.
    pub fn load_pins(&self, account: &AccountId, of: &ConversationId) -> RequestId {
        self.command(|live, request| live.pins(request, account, of, Pinning::Look))
    }

    /// `words` are read above the conversation. Collect the new list with [`Self::take_pins`].
    pub fn pin_message(
        &self,
        account: &AccountId,
        of: &ConversationId,
        local_id: i64,
        words: &str,
    ) -> RequestId {
        let what = Pinning::Pin(local_id, words.into());
        self.command(|live, request| live.pins(request, account, of, what))
    }

    /// The same for a note or a poll of a group, by its id on the board.
    pub fn pin_item(
        &self,
        account: &AccountId,
        of: &ConversationId,
        kind: PinKind,
        item: &str,
    ) -> RequestId {
        let what = Pinning::Item(kind, item.into());
        self.command(|live, request| live.pins(request, account, of, what))
    }

    /// Puts a pin of a group before all others.
    pub fn pin_first(&self, account: &AccountId, of: &ConversationId, pin: &str) -> RequestId {
        let what = Pinning::First(pin.into());
        self.command(|live, request| live.pins(request, account, of, what))
    }

    /// `pin` is the id of the pin. Collect the new list with [`Self::take_pins`].
    pub fn release_pin(&self, account: &AccountId, of: &ConversationId, pin: &str) -> RequestId {
        let what = Pinning::Release(pin.into());
        self.command(|live, request| live.pins(request, account, of, what))
    }

    pub fn take_pins(&self, request: RequestId) -> Option<Vec<Pin>> {
        match self.live()?.take_result(request)? {
            Fetched::Pins(pins) => Some(pins),
            _ => None,
        }
    }

    /// Where the message is that an answer or a pin points to, by the numbers that these name.
    /// Collect its local id with [`Self::take_place`].
    pub fn find_original(
        &self,
        account: &AccountId,
        of: &ConversationId,
        server_id: &str,
        client_id: &str,
    ) -> RequestId {
        self.command(|live, request| {
            live.find_original(request, account, of, server_id, client_id);
        })
    }

    pub fn take_place(&self, request: RequestId) -> Option<i64> {
        match self.live()?.take_result(request)? {
            Fetched::Place(local_id) => Some(local_id),
            _ => None,
        }
    }

    /// Reads what is written in a picture. Collect it with [`Self::take_words`]. The one that is read now is given up
    /// with [`Self::cancel`].
    pub fn load_words(&self, account: &AccountId, url: &str) -> RequestId {
        self.command(|live, request| live.load_words(request, account, url))
    }

    /// In the order in which one reads.
    pub fn take_words(&self, request: RequestId) -> Option<Vec<Word>> {
        match self.live()?.take_result(request)? {
            Fetched::Words(words) => Some(words),
            _ => None,
        }
    }

    /// Nobody looks at pictures any more, so what reads them can go.
    pub fn close_eyes(&self) {
        if let Some(live) = self.live() {
            live.close_eyes();
        }
    }

    /// Asks the service what is behind a link. This computer does not connect to the page. Collect it with
    /// [`Self::take_link`].
    pub fn preview_link(&self, account: &AccountId, link: &str) -> RequestId {
        self.command(|live, request| live.preview_link(request, account, link.to_owned()))
    }

    /// `None` as well if the page says nothing about itself.
    pub fn take_link(&self, request: RequestId) -> Option<LinkPreview> {
        match self.live()?.take_result(request)? {
            Fetched::Page(page) => page,
            _ => None,
        }
    }

    /// Texts that the user has prepared. Collect them with [`Self::take_quick_messages`].
    pub fn load_quick_messages(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.quick_messages(request, account, Quick::Look))
    }

    /// A new one if its id is 0. Fails with `Rejected` if there is no room for more. Collect the new list
    /// with [`Self::take_quick_messages`].
    pub fn save_quick_message(&self, account: &AccountId, message: QuickMessage) -> RequestId {
        self.command(|live, request| live.quick_messages(request, account, Quick::Save(message)))
    }

    /// Collect the new list with [`Self::take_quick_messages`].
    pub fn remove_quick_message(&self, account: &AccountId, id: i64) -> RequestId {
        self.command(|live, request| live.quick_messages(request, account, Quick::Remove(id)))
    }

    pub fn take_quick_messages(&self, request: RequestId) -> Option<Vec<QuickMessage>> {
        match self.live()?.take_result(request)? {
            Fetched::Quick(messages) => Some(messages),
            _ => None,
        }
    }

    /// Calls a friend. Done as soon as it has begun; [`Self::call_state`] tells how it goes on, and
    /// [`Change::Call`] when. Fails with `Rejected` if there is a call already.
    /// `shows` whether they are to see us.
    pub fn call(&self, account: &AccountId, person: &str, shows: bool) -> RequestId {
        self.command(|live, request| live.call(request, account, person, shows))
    }

    /// The same with a group, where these people are asked. Fails with `Rejected` as well unless
    /// [`Self::take_group_calls`] allows it.
    pub fn call_group(
        &self,
        account: &AccountId,
        group: &str,
        people: Vec<String>,
        shows: bool,
    ) -> RequestId {
        self.command(|live, request| live.call_group(request, account, group, people, shows))
    }

    /// The call that is going on or rings, or how the last one has ended.
    pub fn call_state(&self) -> Option<CallState> {
        self.live()?.calls().state()
    }

    /// Everybody who waits for us to pick up, the first one first. That is also the one of [`Self::call_state`] while no
    /// call goes on.
    pub fn ringing_calls(&self) -> Vec<CallState> {
        self.live()
            .map_or_else(Vec::new, |live| live.calls().ringing())
    }

    /// Picks up one of [`Self::ringing_calls`], by [`CallState::number`]. A call that goes on ends before that, and the
    /// others go on ringing without a sound.
    pub fn pick_call(&self, number: u64) {
        if let Some(live) = self.live() {
            live.calls().pick(number);
        }
    }

    pub fn decline_call(&self, number: u64) {
        if let Some(live) = self.live() {
            live.calls().decline(number);
        }
    }

    /// The picture of the other side to be seen now, or none if it is still the last one. How large it is and
    /// whether there is any tells [`CallState::sight`].
    pub fn take_call_picture(&self) -> Option<FilmPicture> {
        self.live()?.calls().take_picture()
    }

    /// The same of somebody in the call of a group, by [`CallPartner::id`].
    pub fn take_partner_picture(&self, partner: u32) -> Option<FilmPicture> {
        self.live()?.calls().take_partner_picture(partner)
    }

    /// How somebody in the call of a group looks in a recording while they are not seen, for a tile 480 by 360 large, and
    /// their name, which stands in its lower left corner. Both without anything to see through.
    pub fn dress_partner(&self, partner: u32, card: FilmPicture, label: FilmPicture) {
        if let Some(live) = self.live() {
            live.calls().dress(partner, card, label);
        }
    }

    /// Asks further people of the group into the call that goes on. [`CallRoom::could_not_add`] tells if that was refused.
    pub fn add_to_call(&self, people: Vec<String>) {
        if let Some(live) = self.live() {
            let _ = live.calls().add(people);
        }
    }

    /// The same of our own picture, see [`CallState::own_sight`].
    pub fn take_own_picture(&self) -> Option<FilmPicture> {
        self.live()?.calls().take_own_picture()
    }

    /// Switches our camera on or off, as [`CallState::showing`] tells. Before somebody has picked up it is only a
    /// wish. The first time, this fetches OpenH264 from Cisco.
    pub fn show_in_call(&self, shows: bool) {
        if let Some(live) = self.live() {
            let _ = live.calls().show(shows.then_some(View::Camera));
        }
    }

    /// Shows a screen instead of ourselves, as [`CallState::shows_screen`] tells. [`Self::show_in_call`] goes back or
    /// ends it.
    pub fn show_screen_in_call(&self, place: ScreenPlace) {
        if let Some(live) = self.live() {
            let _ = live.calls().show(Some(View::Screen(place)));
        }
    }

    /// How much room the pictures of each account may take. If there are more, those that were not looked at for the
    /// longest time go at once. They can be fetched again. 0 is as much as there is.
    pub fn limit_pictures(&self, megabytes: u32) {
        if let Some(live) = self.live() {
            live.limit_pictures(match megabytes {
                0 => u64::MAX,
                some => u64::from(some.max(50)) << 20,
            });
        }
    }

    /// Whether pictures that others send to this account are fetched as soon as they arrive, also those that nobody looks at. They are kept like
    /// all others, and can be seen here even if they are recalled.
    pub fn fetch_ahead(&self, account: &AccountId, ahead: bool) {
        if let Some(live) = self.live() {
            live.fetch_ahead(account, ahead);
        }
    }

    /// Whether calls to this account ring here. Otherwise the phone rings alone, and nobody is told that we are here.
    pub fn take_calls(&self, account: &AccountId, are_taken: bool) {
        if let Some(live) = self.live() {
            live.calls().take(account, are_taken);
        }
    }

    /// Whether calls in groups ring here. Not from the start: they have not been tried with the real service yet.
    pub fn take_group_calls(&self, are_taken: bool) {
        if let Some(live) = self.live() {
            live.calls().take_rooms(are_taken);
        }
    }

    /// The microphones, loudspeakers and cameras that are plugged in, for [`choose_device`].
    /// [`Self::take_devices`] has them.
    pub fn find_devices(&self) -> RequestId {
        self.command(Live::find_devices)
    }

    pub fn take_devices(&self, request: RequestId) -> Option<Vec<(DeviceKind, DeviceName)>> {
        match self.live()?.take_result(request)? {
            Fetched::Devices(devices) => Some(devices),
            _ => None,
        }
    }

    /// Cisco wants that the person can switch OpenH264 off. Without it there is no picture of us.
    pub fn allow_openh264(&self, is_allowed: bool) {
        if let Some(live) = self.live() {
            live.calls().openh264().allow(is_allowed);
        }
    }

    /// Keeps the call that is going on in a file, or ends that. `base` is without an ending, which is `m4a` or, if
    /// anything is seen, `mp4`. [`CallState::taping`] tells how it goes and where it is. It ends with the call.
    pub fn tape_call(&self, base: Option<PathBuf>) {
        if let Some(live) = self.live() {
            let _ = live.calls().tape(base);
        }
    }

    /// Picks up. Nothing happens if nobody is calling.
    pub fn accept_call(&self) {
        if let Some(live) = self.live() {
            let _ = live.calls().accept();
        }
    }

    /// Hangs up, gives up or declines, whatever there is to end.
    pub fn hang_up_call(&self) {
        if let Some(live) = self.live() {
            let _ = live.calls().hang_up();
        }
    }

    pub fn mute_call(&self, muted: bool) {
        if let Some(live) = self.live() {
            let _ = live.calls().mute(muted);
        }
    }

    /// Neither side hears or sees the other until it is taken back. Only for a call that has begun.
    pub fn hold_call(&self, held: bool) {
        if let Some(live) = self.live() {
            let _ = live.calls().hold(held);
        }
    }

    /// Forgets a call that is over.
    pub fn dismiss_call(&self) {
        if let Some(live) = self.live() {
            live.calls().dismiss();
        }
    }

    /// Asks where the application comes from whether there is a newer version than this one. Collect it with
    /// [`Self::take_release`].
    pub fn look_for_update(&self, current: &str) -> RequestId {
        self.command(|live, request| live.look_for_update(request, current))
    }

    /// The inner one is `None` if there is nothing newer.
    pub fn take_release(&self, request: RequestId) -> Option<Option<Release>> {
        match self.live()?.take_result(request)? {
            Fetched::Release(release) => Some(release.map(|release| *release)),
            _ => None,
        }
    }

    /// Fetches the file of the version found last whose name ends like that, once its signature has been
    /// checked. [`Self::take_path`] tells where it is, and [`Self::progress`] how much of it.
    pub fn fetch_update(&self, ending: &str, folder: &Path) -> RequestId {
        self.command(|live, request| live.fetch_update(request, ending, folder))
    }

    /// Brings in what the phone has since then. Someone has to agree there. `Change::Progress` with this
    /// request tells that [`Self::history_step`] has moved on. `Rejected` is a no on the phone,
    /// `Unavailable` a phone that cannot, and `Timeout` one that does not answer. [`Self::take_size`]
    /// tells how many messages there were.
    pub fn bring_history(&self, account: &AccountId, from_ms: i64) -> RequestId {
        self.command(|live, request| live.bring_history(request, account, from_ms))
    }

    /// Writes the history into one file that opens with the password. [`Self::progress`] tells how far it
    /// is, [`Self::cancel`] ends it, and [`Self::take_size`] tells how many messages it has.
    pub fn back_up(&self, account: &AccountId, to: &Path, password: &str) -> RequestId {
        self.command(|live, request| live.back_up(request, account, to, password))
    }

    /// Gives the history to another computer in the same network that says this code, once. [`Self::progress`] tells how
    /// far it is: from a fifth on, the other one can come. `Unavailable` means that this computer cannot be reached, because
    /// another application, or this one for another account, is in the way. `Timeout` means that nobody came.
    pub fn offer_history(&self, account: &AccountId, code: &str) -> RequestId {
        self.command(|live, request| live.offer_history(request, account, code))
    }

    /// The other side of [`Self::offer_history`]. `address` can be empty; it helps if the other computer is not found, which
    /// is `NotFound`. `Rejected` is a wrong code. [`Self::take_size`] tells how many messages it had.
    pub fn fetch_history(&self, account: &AccountId, code: &str, address: &str) -> RequestId {
        self.command(|live, request| live.fetch_history(request, account, code, address))
    }

    /// A new code for [`Self::offer_history`], in parts that can be read out. Empty if there is no chance to be had.
    pub fn new_moving_code() -> String {
        moving::new_code().unwrap_or_default()
    }

    /// Where other computers in the network can reach this one, or empty.
    pub fn own_address() -> String {
        moving::own_address()
            .map(|address| address.to_string())
            .unwrap_or_default()
    }

    /// Encrypts a conversation with one person, so that only the devices of both can read what is written from then
    /// on. The first time, this gives the service keys of this computer. `Unavailable` means that the person has no
    /// device that can do it.
    pub fn encrypt(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        self.command(|live, request| live.encrypt(request, account, id))
    }

    /// Whether the keys of the other person are not what they were. That is so when they have a new device, or when somebody
    /// is between the two. [`Self::trust`] says that it is fine.
    pub fn is_doubted(&self, account: &AccountId, id: &ConversationId) -> bool {
        let account = self.live().and_then(|live| live.account(account));
        account.is_some_and(|account| account.is_doubted(id))
    }

    pub fn trust(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        self.command(|live, request| live.trust(request, account, id))
    }

    /// Sixty digits. If the other person sees the same ones, nobody is between the two. Collect them with
    /// [`Self::take_safety_code`].
    pub fn load_safety_code(&self, account: &AccountId, id: &ConversationId) -> RequestId {
        self.command(|live, request| live.load_safety_code(request, account, id))
    }

    pub fn take_safety_code(&self, request: RequestId) -> Option<String> {
        match self.live()?.take_result(request)? {
            Fetched::Code(code) => Some(code),
            _ => None,
        }
    }

    pub fn is_encrypted(&self, account: &AccountId, id: &ConversationId) -> bool {
        let account = self.live().and_then(|live| live.account(account));
        account.is_some_and(|account| account.is_sealed(id))
    }

    /// Hands the messages that are here to the phone. Once this is done, somebody has to agree there. The service
    /// keeps the backup for some days, sealed with a key that it could make itself. [`Self::progress`] tells how
    /// far it is, [`Self::cancel`] ends it, and [`Self::take_size`] tells how many messages it has. `NotFound`
    /// means that there is nothing, and `Rejected` that the service does not want it now.
    pub fn back_up_for_phone(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.back_up_for_phone(request, account))
    }

    /// Adds what is in such a file and not here. `Rejected` is a wrong password or no such file at all,
    /// `WrongAccount` the history of someone else, and `Unavailable` a file of a newer version or a
    /// damaged one. After [`Self::cancel`], what has been added stays.
    pub fn take_in(&self, account: &AccountId, from: &Path, password: &str) -> RequestId {
        self.command(|live, request| live.take_in(request, account, from, password))
    }

    /// `None` if nothing is being brought in.
    pub fn history_step(&self, account: &AccountId) -> Option<TransferStep> {
        self.live()?.account(account)?.history.step()
    }

    /// What has arrived stays.
    pub fn cancel_history(&self, account: &AccountId) {
        if let Some(account) = self.live().and_then(|live| live.account(account)) {
            account.history.cancel();
        }
    }

    /// Polls and notes of a group. `Change::Reminders` tells when it is time to ask again.
    pub fn load_board(&self, account: &AccountId, group: &str) -> RequestId {
        self.command(|live, request| live.load_board(request, account, group))
    }

    pub fn take_board(&self, request: RequestId) -> Option<Vec<BoardItem>> {
        match self.live()?.take_result(request)? {
            Fetched::Board(items) => Some(items),
            _ => None,
        }
    }

    pub fn load_poll(&self, account: &AccountId, poll: i64) -> RequestId {
        self.command(|live, request| live.load_poll(request, account, poll))
    }

    pub fn take_poll(&self, request: RequestId) -> Option<Poll> {
        match self.live()?.take_result(request)? {
            Fetched::Poll(poll) => Some(*poll),
            _ => None,
        }
    }

    pub fn board_act(&self, account: &AccountId, group: &str, act: BoardAct) -> RequestId {
        self.command(|live, request| live.board_act(request, account, group, act))
    }

    /// Plays the recording at the address, from where it stands if it was the last one. Collect with
    /// [`Self::take_peaks`] how loud it is.
    pub fn play_voice(&self, account: &AccountId, url: &str) -> RequestId {
        self.command(|live, request| live.play_voice(request, account, url))
    }

    /// From 0 to 255, in equal parts from beginning to end.
    pub fn take_peaks(&self, request: RequestId) -> Option<Vec<u8>> {
        match self.live()?.take_result(request)? {
            Fetched::Peaks(peaks) => Some(peaks),
            _ => None,
        }
    }

    /// To be asked for several times a second while something plays.
    pub fn voice_state(&self) -> PlayerState {
        self.live()
            .map(|live| live.player().state())
            .unwrap_or_default()
    }

    pub fn pause_voice(&self) {
        if let Some(live) = self.live() {
            live.player().pause();
        }
    }

    pub fn seek_voice(&self, position_ms: u32) {
        if let Some(live) = self.live() {
            live.player().seek(position_ms);
        }
    }

    pub fn stop_voice(&self) {
        if let Some(live) = self.live() {
            live.player().stop();
        }
    }

    /// Fetches a film or a moving picture. Success means that it can be shown with
    /// [`Self::show_film`]. Fails with `Rejected` if it is too large or of an unknown kind.
    pub fn open_film(&self, account: &AccountId, url: &str, silent: bool) -> RequestId {
        self.command(|live, request| live.open_film(request, account, url, silent))
    }

    /// Makes the film that was asked for with this request available as [`Self::film`], halted.
    pub fn show_film(&self, request: RequestId) -> bool {
        self.live().is_some_and(|live| live.show_film(request))
    }

    pub fn film(&self, request: RequestId) -> Option<Arc<Film>> {
        self.live()?.film(request)
    }

    /// Also gives up fetching it.
    pub fn close_film(&self, request: RequestId) {
        if let Some(live) = self.live() {
            live.close_film(request);
        }
    }

    /// Opens the microphone. Fails with `Unavailable` if there is none or it may not be used.
    pub fn start_recording(&self) -> RequestId {
        self.command(|live, request| live.start_recording(request))
    }

    /// To be asked for several times a second while something is recorded.
    pub fn recording_state(&self) -> RecorderState {
        self.live()
            .map(|live| live.recorder().state())
            .unwrap_or_default()
    }

    /// Closes the microphone and forgets what was said.
    pub fn cancel_recording(&self) {
        if let Some(live) = self.live() {
            live.recorder().cancel();
        }
    }

    /// Closes the microphone and sends what was said. Success means that the message is in the
    /// conversation.
    pub fn send_recording(&self, account: &AccountId, to: &ConversationId) -> RequestId {
        self.command(|live, request| live.send_recording(request, account, to))
    }

    /// Has the service turn a voice message into text, which becomes the message's body. Fails
    /// with `NotFound` if there are no words in it.
    pub fn read_voice(&self, account: &AccountId, local_id: i64) -> RequestId {
        self.command(|live, request| live.read_voice(request, account, local_id))
    }

    /// Fetches something that never changes, whose SHA-256 is `sum`. Collect it with [`Self::take_bytes`].
    pub fn load_exactly(&self, account: &AccountId, url: &str, sum: &str) -> RequestId {
        self.command(|live, request| live.load_exactly(request, account, url, sum))
    }

    pub fn take_bytes(&self, request: RequestId) -> Option<Vec<u8>> {
        match self.live()?.take_result(request)? {
            Fetched::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// Reads the bank card at the address of a message. Collect it with [`Self::take_bank_card`].
    pub fn load_bank_card(&self, account: &AccountId, url: &str) -> RequestId {
        self.command(|live, request| live.load_bank_card(request, account, url))
    }

    /// A PNG of the code with which banking applications send money there. `bin` names the bank between banks.
    pub fn account_code(bin: &str, number: &str) -> Option<Vec<u8>> {
        let card = BankCard {
            bin: bin.into(),
            number: number.into(),
            ..BankCard::default()
        };
        im_auth::draw_code(&card.code()?)
    }

    /// With a PNG of its code, which is empty if there is none.
    pub fn take_bank_card(&self, request: RequestId) -> Option<(BankCard, Vec<u8>)> {
        match self.live()?.take_result(request)? {
            Fetched::BankCard(card, code) => Some((card, code)),
            _ => None,
        }
    }

    /// Tries again to open an account that was unavailable.
    pub fn reopen(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.reopen(request, account))
    }

    /// Who signed in, once the login is authorized.
    pub fn login_account(&self, id: LoginId) -> Option<AccountId> {
        self.live()?.login_account(id)
    }

    /// Ends the session on this machine. The history stays and can be read. Refused while the
    /// account is unavailable, because its session may still be good.
    pub fn sign_out(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.sign_out(request, account))
    }

    /// Removes the account with its history from this machine. If that fails the account stays,
    /// signed out.
    pub fn delete_data(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.delete_data(request, account))
    }

    /// Loads a picture and decodes it for the frame in which it will be shown. Collect it with
    /// [`Self::take_picture`] once the request is answered.
    pub fn load_picture(&self, account: &AccountId, url: &str, frame: Frame) -> RequestId {
        self.command(|live, request| live.load_picture(request, account, url, frame))
    }

    pub fn take_picture(&self, request: RequestId) -> Option<Picture> {
        match self.live()?.take_result(request)? {
            Fetched::Picture(picture) => Some(picture),
            _ => None,
        }
    }

    /// Saves what is at the address into a folder. The name is made safe, and nothing is
    /// overwritten. [`Self::take_path`] tells where it is once the request is answered.
    pub fn save_file(
        &self,
        account: &AccountId,
        url: &str,
        folder: &Path,
        name: &str,
    ) -> RequestId {
        self.command(|live, request| live.save_file(request, account, url, folder, name))
    }

    pub fn take_path(&self, request: RequestId) -> Option<PathBuf> {
        match self.live()?.take_result(request)? {
            Fetched::Path(path) => Some(path),
            _ => None,
        }
    }

    /// Finds out how much space the pictures on this machine take. Collect the bytes with
    /// [`Self::take_size`].
    pub fn measure_pictures(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.measure_pictures(request, account))
    }

    pub fn take_size(&self, request: RequestId) -> Option<u64> {
        match self.live()?.take_result(request)? {
            Fetched::Size(size) => Some(size),
            _ => None,
        }
    }

    /// Removes the pictures from this machine. They are fetched again when needed.
    pub fn clear_pictures(&self, account: &AccountId) -> RequestId {
        self.command(|live, request| live.clear_pictures(request, account))
    }

    /// How much of a transfer is done, and how much there is in all, or 0 if nobody knows.
    pub fn progress(&self, request: RequestId) -> Option<(u64, u64)> {
        self.live()?.progress(request)
    }

    /// Gives up on a picture or a transfer. It will not be answered.
    pub fn cancel(&self, request: RequestId) {
        if let Some(live) = self.live() {
            live.cancel(request);
        }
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

    fn page(&self, account: &AccountId, id: &ConversationId, paging: Paging) -> RequestId {
        let request = self.next_request();
        match &self.source {
            Source::Demo(demo) => {
                let result = demo.page(&self.changes, account, id, paging);
                self.changes.mark(Change::CommandDone { request, result });
            }
            Source::Live(live) => live.page(request, account, id, paging),
        }
        request
    }

    /// Commands that only make sense for real accounts.
    fn command(&self, run: impl FnOnce(&Live, RequestId)) -> RequestId {
        let Some(live) = self.live() else {
            return self.reject(ErrorCode::Rejected);
        };
        let request = self.next_request();
        run(live, request);
        request
    }

    fn live(&self) -> Option<&Live> {
        match &self.source {
            Source::Demo(_) => None,
            Source::Live(live) => Some(live),
        }
    }

    fn next_request(&self) -> RequestId {
        self.next_request.fetch_add(1, Ordering::Relaxed)
    }
}
