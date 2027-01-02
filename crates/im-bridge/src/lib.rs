//! The only door between Rust and C++. Converts types and stops panics; holds no logic.

mod convert;
#[cfg(feature = "test-hooks")]
mod fake;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Once};

use cxx::UniquePtr;
use im_engine::{
    BoardAct, DeviceKind, Engine, EngineConfig, FilmPicture, Frame, FriendAct, FriendRequest,
    GroupAct, GroupSetting, LabelChange, LoginId, OwnChange, PhoneLogin, PollRules, Repeat,
    RequestId, Shared, StickerChoice, TransferStep, Waker, keep_log, sticker_url,
};
use im_model::{
    AccountId, ConversationId, ErrorCode, Gender, Gif, Label, LinkPreview, Mention, PinKind,
    QuickMessage, StickerId, Style,
};

use convert::{
    account_item, board_entry, call_item, change_item, contact_item, conversation_item, group_item,
    hit_item, key, label_item, login_item, message_item, parse_key, person_item, picture_item,
    poll_item,
};

#[cxx::bridge(namespace = "im::ffi")]
#[allow(clippy::too_many_arguments)] // The interface cannot take a struct of borrowed texts.
mod ffi {
    struct ConversationItem {
        key: String,
        title: String,
        /// The address of a picture, or empty. So for all others.
        avatar: String,
        preview: String,
        preview_outgoing: bool,
        preview_sender: String,
        preview_recalled: bool,
        preview_kind: MessageKind,
        last_ts_ms: i64,
        unread: u32,
        /// As unread, by hand.
        marked: bool,
        /// In the box for those that matter less.
        aside: bool,
        pinned: bool,
        muted_until_ms: i64,
        /// The id of its label, or 0.
        label: i64,
        /// Only to be shown to someone who knows the digits.
        hidden: bool,
        /// How long new messages stay, or 0 for ever.
        lifetime_ms: i64,
    }

    struct VoiceItem {
        /// The address of what was played last, or empty.
        url: String,
        playing: bool,
        position_ms: u32,
        duration_ms: u32,
    }

    enum Gender {
        Unknown,
        Male,
        Female,
    }

    enum Shared {
        Pictures,
        Files,
        Links,
    }

    #[derive(Clone)]
    struct PersonItem {
        /// Empty if there is nobody.
        id: String,
        name: String,
        own_name: String,
        avatar: String,
        large_avatar: String,
        about: String,
        birthday: String,
        gender: Gender,
        cover: String,
        phone: String,
        /// The ids of groups that both of us are in.
        groups: Vec<String>,
        is_friend: bool,
        is_blocked: bool,
        is_official: bool,
        /// What was said with a request.
        words: String,
        /// Of a request: by them, or else by us.
        received: bool,
        /// If the service has only suggested them, what is to be the words of `FriendDeed::Dismiss`. Empty otherwise.
        suggestion: String,
    }

    enum GroupRole {
        Owner,
        Deputy,
        Member,
    }

    struct MemberItem {
        id: String,
        name: String,
        avatar: String,
        role: GroupRole,
    }

    struct GroupItem {
        /// Empty if there is none.
        id: String,
        name: String,
        avatar: String,
        about: String,
        members: Vec<MemberItem>,
        /// Also if not all of them are listed.
        total: u32,
        role: GroupRole,
        /// Whether each `GroupSetting` is on, in their order.
        settings: Vec<bool>,
        link: String,
        waiting: Vec<MemberItem>,
        blocked: Vec<MemberItem>,
    }

    enum GroupDeed {
        Add,
        Remove,
        Rename,
        Promote,
        Demote,
        HandOver,
        Leave,
        LeaveSilently,
        Dissolve,
        OpenLink,
        CloseLink,
        LetIn,
        TurnAway,
        Block,
        Unblock,
    }

    enum FriendDeed {
        Ask,
        TakeBack,
        Accept,
        Reject,
        Remove,
        Block,
        Unblock,
        Rename,
        BlockOfficial,
        UnblockOfficial,
        Dismiss,
    }

    struct FilmItem {
        playing: bool,
        /// It would go on, but what comes next is not there yet.
        waiting: bool,
        position_ms: u32,
        duration_ms: u32,
        /// As it has to be shown, after turning. 0 if there is no such film.
        width: u32,
        height: u32,
        /// Clockwise, in quarters.
        turns: u8,
    }

    struct RecorderItem {
        recording: bool,
        duration_ms: u32,
        /// The loudest since the last time somebody asked, from 0 to 255.
        level: u8,
        /// Nothing more is taken in.
        full: bool,
    }

    enum DeviceSort {
        Microphone,
        Loudspeaker,
        Camera,
    }

    /// One that is plugged in.
    struct DeviceItem {
        sort: DeviceSort,
        id: String,
        name: String,
    }

    struct ReleaseItem {
        /// Empty if there is nothing newer.
        version: String,
        page: String,
    }

    enum HistoryStep {
        /// Nothing is being brought in.
        Idle,
        Calling,
        /// Somebody has to agree on the phone.
        Asking,
        Receiving,
    }

    struct HistoryItem {
        step: HistoryStep,
        /// Conversations.
        done: u32,
        all: u32,
        messages: u32,
    }

    struct PollOptionItem {
        id: i64,
        text: String,
        votes: u32,
        ours: bool,
        /// The ids of the others.
        voters: Vec<String>,
    }

    struct PollRulesItem {
        several: bool,
        extendable: bool,
        anonymous: bool,
        hidden: bool,
        /// 0 if it stays open.
        closes_ms: i64,
    }

    struct PollItem {
        /// 0 if there is none.
        id: i64,
        question: String,
        options: Vec<PollOptionItem>,
        voters: u32,
        rules: PollRulesItem,
        closed: bool,
        ours: bool,
        created_ms: i64,
    }

    /// A poll, or else a note.
    struct BoardEntry {
        poll: PollItem,
        note: String,
        text: String,
        creator: String,
        ours: bool,
        created_ms: i64,
    }

    /// From `HungUp` on it is over.
    enum CallStep {
        None,
        Calling,
        Ringing,
        Connecting,
        Talking,
        HungUp,
        GivenUp,
        Declined,
        NoAnswer,
        Elsewhere,
        Refused,
        Lost,
        NoDevice,
    }

    /// Whether the other side can see us.
    enum CallShowing {
        Off,
        Preparing,
        On,
        NoCamera,
        NoCoder,
        NoScreen,
    }

    /// Somebody in the call of a group.
    struct CallPartnerItem {
        /// Tells them from the others in this call.
        id: u32,
        /// Empty if nobody knows them.
        person: String,
        silent: bool,
        /// Of their picture, or 0 if there is none.
        width: u32,
        height: u32,
    }

    /// Empty with the step `None`.
    struct CallItem {
        /// Tells it from the others.
        number: u64,
        account: String,
        /// The other side, or whoever calls a group.
        person: String,
        /// Whether it is the call of a group, in which conversation if anybody knows, and who takes part beside us.
        in_group: bool,
        group: String,
        others: Vec<CallPartnerItem>,
        /// The last ones who were asked were not let in.
        could_not_add: bool,
        incoming: bool,
        /// Whoever calls wants to be seen as well.
        video: bool,
        /// Of the picture of the other side, or 0 if there is none.
        width: u32,
        height: u32,
        showing: CallShowing,
        /// It is a screen, and not we ourselves.
        shows_screen: bool,
        /// Of our own picture, or 0 if there is none.
        own_width: u32,
        own_height: u32,
        /// For how long the call has been kept in a file, or -1 if it is not.
        tape_s: i64,
        /// The last file that is whole, or empty.
        tape_file: String,
        tape_failed: bool,
        step: CallStep,
        talked_ms: i64,
        muted: bool,
        /// Neither side hears or sees the other for now.
        held: bool,
        /// Nobody hears us, because there is no microphone.
        deaf: bool,
        /// The other side has turned its microphone off.
        silent_there: bool,
        weak: bool,
        level: u8,
    }

    /// What is behind a link. Without a title if there is nothing.
    #[derive(Default)]
    struct LinkItem {
        url: String,
        title: String,
        description: String,
        site: String,
        picture: String,
    }

    struct InvitationItem {
        group: String,
        name: String,
        avatar: String,
        /// Who invites us.
        by: String,
        waits: bool,
    }

    /// A prepared text.
    struct QuickItem {
        id: i64,
        keyword: String,
        text: String,
    }

    struct ReminderItem {
        id: String,
        title: String,
        start_ms: i64,
        /// 0 never, 1 daily, 2 weekly, 3 monthly.
        repeat: u8,
        ours: bool,
        /// How many of a group come, and how many do not.
        yes: u32,
        no: u32,
        /// Whether we come: 0 not said, 1 yes, 2 no.
        answer: u8,
    }

    /// Who of a group said what about a reminder, by their ids.
    #[derive(Default)]
    struct ReminderAnswers {
        yes: Vec<String>,
        no: Vec<String>,
    }

    /// Something that is written in a picture. Places are parts of its width and height.
    struct WordItem {
        text: String,
        /// Counted from 0, in the order in which one reads.
        line: u32,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    }

    /// A text that is to be sent at a certain time.
    struct LaterItem {
        id: i64,
        due_ms: i64,
        text: String,
        /// Its time has passed without a chance to send it.
        missed: bool,
    }

    /// A picture of us that others see or have seen.
    struct OwnPictureItem {
        id: String,
        url: String,
    }

    struct PresenceItem {
        id: String,
        seen_ms: i64,
    }

    /// A message that everyone in a conversation keeps in sight.
    struct PinItem {
        id: String,
        /// Neither is a message.
        is_note: bool,
        is_poll: bool,
        message: QuoteItem,
        /// Who pinned it, and when.
        creator: String,
        created_ms: i64,
    }

    /// All empty if there is none.
    struct BankCardItem {
        bank: String,
        number: String,
        holder: String,
        /// A PNG, or empty.
        code: Vec<u8>,
    }

    struct AccountSettingsItem {
        /// False if they could not be had. The rest means nothing then.
        known: bool,
        values: Vec<SettingItem>,
    }

    /// By the name that the service gives it, see `im_auth::settings`.
    struct SettingItem {
        name: String,
        value: i64,
    }

    struct LabelItem {
        id: i64,
        name: String,
        /// As `#rrggbb`, or empty.
        color: String,
    }

    struct ContactItem {
        key: String,
        name: String,
        avatar: String,
    }

    struct MessageItem {
        local_id: i64,
        sender_id: String,
        sender_name: String,
        sender_avatar: String,
        body: String,
        ts_ms: i64,
        outgoing: bool,
        kind: MessageKind,
        state: MessageState,
        recalled: bool,
        /// Removed here. It can be brought back.
        removed: bool,
        /// Whether it goes away by itself.
        passing: bool,
        /// Whether the server knows it, so that others can find it.
        on_server: bool,
        /// Whether an answer can name it.
        answerable: bool,
        reached: Reached,
        /// Who has seen it, if it is ours and in a group.
        seen_by: Vec<String>,
        mentions: Vec<MentionItem>,
        styles: Vec<StyleItem>,
        attachment: AttachmentItem,
        /// `id` is empty if nothing is quoted.
        quote: QuoteItem,
        reactions: Vec<ReactionItem>,
    }

    enum Reached {
        Server,
        Device,
        Eyes,
    }

    /// Positions count UTF-16 units, as Qt does.
    /// `look` as the service writes it, such as `b,c_db342e`.
    struct StyleItem {
        start: u32,
        length: u32,
        look: String,
    }

    struct MentionItem {
        /// Empty for everyone.
        user_id: String,
        start: u32,
        length: u32,
    }

    enum MessageKind {
        Text,
        Unsupported,
        Photo,
        Sticker,
        File,
        Voice,
        Video,
        Gif,
        Link,
        Notice,
        Contact,
        Location,
        Reminder,
        BankCard,
        Drawn,
        Poll,
        Call,
    }

    /// Fields that do not apply are empty or 0.
    #[derive(Default)]
    struct AttachmentItem {
        url: String,
        thumb: String,
        name: String,
        size: u64,
        width: u32,
        height: u32,
        duration_ms: u32,
        album: String,
        album_place: u32,
    }

    struct QuoteItem {
        /// Either may be empty. Both are if nothing is quoted.
        server_id: String,
        client_id: String,
        kind: MessageKind,
        sender_name: String,
        text: String,
    }

    struct ReactionItem {
        icon: String,
        count: u32,
        mine: bool,
    }

    enum MessageState {
        Sending,
        Sent,
        Failed,
        Uncertain,
    }

    struct AccountItem {
        id: String,
        /// By what others know the person, or empty.
        person: String,
        name: String,
        /// The address of a picture, or empty.
        avatar: String,
        status: AccountStatus,
        unread: u32,
        complete: bool,
    }

    enum AccountStatus {
        Connecting,
        Online,
        Offline,
        Expired,
        Unavailable,
    }

    enum LoginStep {
        Gone,
        Requesting,
        WaitingScan,
        WaitingConfirm,
        Authorized,
        Expired,
        Limited,
        Refused,
        Failed,
        /// The letters in the picture are to be read, and given to `answer_login`.
        Letters,
        /// A code that the service has sent in a message is to be given to `answer_login`, or a new password. `code` is why
        /// the last one was refused, or 0.
        Code,
        NewPassword,
    }

    /// Fields that do not apply to `step` are empty. `code` is the server's reason for
    /// `Refused`, and an `ErrorCode` for `Failed`.
    struct LoginItem {
        step: LoginStep,
        png: Vec<u8>,
        expires_at_ms: i64,
        name: String,
        retry_after_s: u32,
        code: i64,
        /// The code has changed and has to be scanned once more, or the last letters were wrong.
        again: bool,
        /// Who signed in, once `step` is `Authorized`.
        account: String,
    }

    enum ChangeKind {
        Login,
        Accounts,
        Conversations,
        Contacts,
        Messages,
        /// Someone is writing in the conversation.
        Typing,
        /// Somewhere there is a reminder more or less.
        Reminders,
        /// Texts that are to be sent later have come or gone.
        Later,
        /// A transfer has moved on.
        Progress,
        /// Files on their way out have moved on.
        Sending,
        /// The call has moved on, or there is a new one.
        Call,
        CommandDone,
    }

    /// Fields that do not apply to `kind` are empty. `request` also numbers logins and transfers. `error` is 0
    /// on success.
    struct ChangeItem {
        kind: ChangeKind,
        account: String,
        conversation: String,
        /// Who is writing there.
        person: String,
        request: u64,
        error: u8,
    }

    /// Rows from top to bottom, four bytes per pixel, colours multiplied by opacity.
    /// `width` is 0 if there is no picture.
    struct PictureItem {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    }

    struct StickerPackItem {
        id: u32,
        name: String,
        icon: String,
    }

    struct GifItem {
        url: String,
        /// One that stands still.
        preview: String,
        width: u32,
        height: u32,
    }

    /// What to look for, under its names in Vietnamese and English.
    struct GifTopicItem {
        name: String,
        english: String,
        words: String,
    }

    #[derive(Default)]
    struct GifPage {
        gifs: Vec<GifItem>,
        more: bool,
    }

    struct StickerItem {
        id: u32,
        category: u32,
        style: u32,
        /// Of its picture.
        url: String,
    }

    struct HitItem {
        conversation: String,
        local_id: i64,
        sender_name: String,
        outgoing: bool,
        kind: MessageKind,
        body: String,
        ts_ms: i64,
    }

    /// Which stickers to load.
    enum StickerSource {
        Recent,
        Pack,
        Words,
        /// That fit what is being written.
        Fitting,
    }

    /// In pixels. 0 does not limit.
    struct FrameItem {
        width: u32,
        height: u32,
        fill: bool,
        radius: u32,
    }

    struct TransferItem {
        done: u64,
        /// 0 if nobody knows.
        all: u64,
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
        /// `service` names the application in the system's key store.
        fn new_core(waker: UniquePtr<UiWaker>, data_dir: &str, service: &str) -> Result<Box<Core>>;
        /// A real engine that talks to a server inside this process.
        fn new_fake_core(waker: UniquePtr<UiWaker>, data_dir: &str) -> Result<Box<Core>>;
        fn tell_fake_server(self: &Core, action: &str, argument: &str);
        /// Into the log. Only where something went wrong in the interface, never what it showed.
        fn note_trouble(what: &str);
        fn keys_in_file(self: &Core) -> bool;
        fn accounts(self: &Core) -> Vec<AccountItem>;
        /// `renew` is an account to sign in again, or empty.
        fn start_login(self: &Core, renew: &str) -> u64;
        fn start_password_login(self: &Core, phone: &str, password: &str, renew: &str) -> u64;
        /// For a forgotten password. See `LoginStep::Code`.
        fn start_password_reset(self: &Core, phone: &str, renew: &str) -> u64;
        fn login(self: &Core, id: u64) -> LoginItem;
        /// Without letters, there is another picture.
        fn answer_login(self: &Core, id: u64, letters: &str);
        fn cancel_login(self: &Core, id: u64);
        /// `reply_to` is the local id of the message that is answered, or 0.
        /// At `due_ms`, or at once if that is 0. Then `reply_to` counts as well.
        fn send_text(
            self: &Core,
            account: &str,
            conversation: &str,
            text: &str,
            reply_to: i64,
            mentions: Vec<MentionItem>,
            styles: Vec<StyleItem>,
            due_ms: i64,
        ) -> u64;
        /// Collected with `take_link`.
        fn preview_link(self: &Core, account: &str, link: &str) -> u64;
        fn take_link(self: &Core, request: u64) -> LinkItem;
        /// Like `send_text`, with what is behind a link in it.
        fn send_link(
            self: &Core,
            account: &str,
            conversation: &str,
            text: &str,
            mentions: Vec<MentionItem>,
            page: LinkItem,
        ) -> u64;
        /// Texts that wait for their time. Collected with `take_later`.
        fn load_later(self: &Core, account: &str, conversation: &str) -> u64;
        fn take_later(self: &Core, request: u64) -> Vec<LaterItem>;
        fn send_later_now(self: &Core, account: &str, id: i64) -> u64;
        fn remove_later(self: &Core, account: &str, id: i64) -> u64;
        /// `paths` are files on this machine. All of them or none.
        fn send_files(
            self: &Core,
            account: &str,
            conversation: &str,
            paths: Vec<String>,
            words: &str,
        ) -> u64;
        /// How far the file of a message has got. `all` is 0 if it is not on its way.
        fn sending_progress(self: &Core, account: &str, local_id: i64) -> TransferItem;
        fn cancel_sending(self: &Core, account: &str, local_id: i64);
        fn send_sticker(
            self: &Core,
            account: &str,
            conversation: &str,
            id: u32,
            category: u32,
            style: u32,
        ) -> u64;
        /// The message, or only `part` of it unless that is empty, into the language with this code. Collected with `take_translation`.
        fn translate(self: &Core, account: &str, local_id: i64, part: &str, into: &str) -> u64;
        fn take_translation(self: &Core, request: u64) -> String;
        /// The popular ones without words. Collected with `take_gifs`.
        fn load_gifs(self: &Core, account: &str, words: &str, from: u32) -> u64;
        fn take_gifs(self: &Core, request: u64) -> GifPage;
        fn load_gif_topics(self: &Core, account: &str) -> u64;
        fn take_gif_topics(self: &Core, request: u64) -> Vec<GifTopicItem>;
        fn send_gif(self: &Core, account: &str, conversation: &str, gif: GifItem) -> u64;
        /// `phone` has to be a whole number. The answer is collected with `take_person`.
        fn find_person(self: &Core, account: &str, phone: &str) -> u64;
        fn load_person(self: &Core, account: &str, id: &str) -> u64;
        /// Without groups and the large picture, which take more questions.
        fn load_profile(self: &Core, account: &str, id: &str) -> u64;
        /// What others see of us. These four are collected with `take_person` too.
        fn load_me(self: &Core, account: &str) -> u64;
        /// The birthday is written like `01/02/1990`.
        fn change_who_i_am(
            self: &Core,
            account: &str,
            name: &str,
            birthday: &str,
            gender: Gender,
        ) -> u64;
        fn change_about_me(self: &Core, account: &str, words: &str) -> u64;
        /// A square JPEG with sides of so many pixels.
        fn change_my_picture(self: &Core, account: &str, jpeg: &[u8], side: u32) -> u64;
        /// Takes one again that we had before, or deletes it for good.
        fn use_my_picture(self: &Core, account: &str, id: &str) -> u64;
        fn forget_my_picture(self: &Core, account: &str, id: &str) -> u64;
        fn load_my_pictures(self: &Core, account: &str) -> u64;
        /// The present one first.
        fn take_my_pictures(self: &Core, request: u64) -> Vec<OwnPictureItem>;
        fn take_person(self: &Core, request: u64) -> PersonItem;
        fn load_friend_requests(self: &Core, account: &str) -> u64;
        /// Friends whose messages we have refused. Collected with `take_members`.
        fn load_blocked(self: &Core, account: &str) -> u64;
        /// When friends were here last.
        fn load_presence(self: &Core, account: &str) -> u64;
        fn take_presence(self: &Core, request: u64) -> Vec<PresenceItem>;
        fn take_friend_requests(self: &Core, request: u64) -> Vec<PersonItem>;
        /// `words` go with `Ask`, and are the name for `Rename`, where none takes it away.
        fn befriend(self: &Core, account: &str, id: &str, deed: FriendDeed, words: &str) -> u64;
        fn load_group(self: &Core, account: &str, group: &str) -> u64;
        /// The answer is collected with `take_group` too.
        fn look_at_link(self: &Core, account: &str, link: &str) -> u64;
        fn take_group(self: &Core, request: u64) -> GroupItem;
        /// `Add` takes several people, most others one or none; `words` is the name for `Rename`.
        fn group_act(
            self: &Core,
            account: &str,
            group: &str,
            deed: GroupDeed,
            people: Vec<String>,
            words: &str,
        ) -> u64;
        /// `setting` is its place among those of `GroupItem`.
        fn set_group_setting(
            self: &Core,
            account: &str,
            group: &str,
            setting: usize,
            on: bool,
        ) -> u64;
        fn set_group_picture(self: &Core, account: &str, group: &str, jpeg: &[u8]) -> u64;
        fn create_group(self: &Core, account: &str, name: &str, people: Vec<String>) -> u64;
        /// The key of the new conversation, or empty.
        fn take_created(self: &Core, request: u64) -> String;
        fn load_invitations(self: &Core, account: &str) -> u64;
        fn take_invitations(self: &Core, request: u64) -> Vec<InvitationItem>;
        fn answer_invitation(self: &Core, account: &str, group: &str, yes: bool) -> u64;
        fn join_group(self: &Core, account: &str, link: &str) -> u64;
        /// Sends what a message says to all of these conversations.
        fn forward(
            self: &Core,
            account: &str,
            local_ids: Vec<i64>,
            conversations: Vec<String>,
        ) -> u64;
        /// `person` is their id.
        fn send_contact(self: &Core, account: &str, conversation: &str, person: &str) -> u64;
        fn load_sticker_packs(self: &Core, account: &str) -> u64;
        fn take_sticker_packs(self: &Core, request: u64) -> Vec<StickerPackItem>;
        /// `pack` and `words` are used if `source` says so.
        fn load_stickers(
            self: &Core,
            account: &str,
            source: StickerSource,
            pack: u32,
            words: &str,
        ) -> u64;
        fn take_stickers(self: &Core, request: u64) -> Vec<StickerItem>;
        /// An empty `icon` takes back all of our reactions.
        fn react(self: &Core, account: &str, local_id: i64, icon: &str) -> u64;
        fn recall(self: &Core, account: &str, local_ids: Vec<i64>) -> u64;
        fn hide(self: &Core, account: &str, local_ids: Vec<i64>) -> u64;
        fn bring_back(self: &Core, account: &str, local_ids: Vec<i64>) -> u64;
        fn retry_send(self: &Core, account: &str, local_id: i64) -> u64;
        /// `tell` lets the others know that we have seen their messages.
        fn mark_read(self: &Core, account: &str, conversation: &str, tell: bool) -> u64;
        fn set_pinned(self: &Core, account: &str, conversation: &str, pinned: bool) -> u64;
        fn set_marked(self: &Core, account: &str, conversation: &str, marked: bool) -> u64;
        fn set_hidden(self: &Core, account: &str, conversation: &str, hidden: bool) -> u64;
        /// Four digits. `old` is empty if there were none.
        fn set_hidden_pin(self: &Core, account: &str, old: &str, fresh: &str) -> u64;
        fn has_hidden_pin(self: &Core, account: &str) -> bool;
        /// Whether there is a box for conversations that matter less.
        fn has_two_boxes(self: &Core, account: &str) -> bool;
        /// How much of the log is kept. Whichever of both is reached first counts.
        fn limit_log(self: &Core, days: u32, megabytes: u32);
        fn set_two_boxes(self: &Core, account: &str, on: bool) -> u64;
        fn set_aside(self: &Core, account: &str, conversation: &str, is_aside: bool) -> u64;
        fn opens_hidden(self: &Core, account: &str, digits: &str) -> bool;
        /// New messages stay for so many ms, or for ever if 0.
        fn set_lifetime(self: &Core, account: &str, conversation: &str, lifetime_ms: i64) -> u64;
        /// Removes its messages from this machine only.
        fn clear_conversation(self: &Core, account: &str, conversation: &str) -> u64;
        /// A new one if `id` is 0. The colour is written as `#rrggbb`.
        fn save_label(self: &Core, account: &str, id: i64, name: &str, color: &str) -> u64;
        fn remove_label(self: &Core, account: &str, id: i64) -> u64;
        /// For so many seconds, for ever if negative, or no longer if 0.
        fn mute(self: &Core, account: &str, conversation: &str, seconds: i64) -> u64;
        /// 0 is no label.
        fn set_label(self: &Core, account: &str, conversation: &str, label: i64) -> u64;
        fn tell_typing(self: &Core, account: &str, conversation: &str) -> u64;
        fn load_members(self: &Core, account: &str, group: &str) -> u64;
        fn take_members(self: &Core, request: u64) -> Vec<ContactItem>;
        fn play_voice(self: &Core, account: &str, url: &str) -> u64;
        fn take_peaks(self: &Core, request: u64) -> Vec<u8>;
        fn voice_state(self: &Core) -> VoiceItem;
        fn pause_voice(self: &Core);
        fn seek_voice(self: &Core, position_ms: u32);
        fn stop_voice(self: &Core);
        fn read_voice(self: &Core, account: &str, local_id: i64) -> u64;
        /// The request names the film afterwards, and `progress` tells how much of it is here.
        fn open_film(self: &Core, account: &str, url: &str, silent: bool) -> u64;
        /// To be called once it is there. It is halted at its first picture.
        fn show_film(self: &Core, film: u64) -> bool;
        fn film_state(self: &Core, film: u64) -> FilmItem;
        /// The picture to be seen now, or none if it is still the last one.
        fn take_film_picture(self: &Core, film: u64) -> PictureItem;
        fn play_film(self: &Core, film: u64);
        fn pause_film(self: &Core, film: u64);
        fn seek_film(self: &Core, film: u64, position_ms: u32);
        /// 1 is as it was filmed. Voices stay as high as they are.
        fn set_film_speed(self: &Core, film: u64, speed: f64);
        fn silence_film(self: &Core, film: u64, silent: bool);
        fn close_film(self: &Core, film: u64);
        /// Succeeds if a code is needed to open the interface.
        fn has_passcode(self: &Core) -> u64;
        fn check_passcode(self: &Core, code: &str) -> u64;
        /// Takes the code away if `fresh` is empty.
        fn change_passcode(self: &Core, old: &str, fresh: &str) -> u64;
        /// Deletes the data of all accounts, and then the code.
        fn forget_passcode(self: &Core) -> u64;
        /// Seconds until another code may be tried.
        fn passcode_wait(self: &Core) -> u32;
        fn start_recording(self: &Core) -> u64;
        fn recording_state(self: &Core) -> RecorderItem;
        fn cancel_recording(self: &Core);
        fn send_recording(self: &Core, account: &str, conversation: &str) -> u64;
        fn look_for_update(self: &Core, current: &str) -> u64;
        fn take_release(self: &Core, request: u64) -> ReleaseItem;
        /// The file of the version found last whose name ends like that. `take_path` tells where it is.
        fn fetch_update(self: &Core, ending: &str, folder: &str) -> u64;
        /// Brings in what the phone has since then. `Progress` with this request tells that `history_step`
        /// has moved on.
        fn bring_history(self: &Core, account: &str, from_ms: i64) -> u64;
        fn history_step(self: &Core, account: &str) -> HistoryItem;
        fn cancel_history(self: &Core, account: &str);
        /// The history in one file that opens with the password. `progress` and `cancel` work for both, and
        /// `take_size` tells how many messages the file has.
        fn back_up(self: &Core, account: &str, to: &str, password: &str) -> u64;
        /// From then on, only the devices of both people can read what is written there.
        fn encrypt(self: &Core, account: &str, conversation: &str) -> u64;
        fn is_encrypted(self: &Core, account: &str, conversation: &str) -> bool;
        /// Whether the keys of the other person are not what they were. `trust` says that it is fine.
        fn is_doubted(self: &Core, account: &str, conversation: &str) -> bool;
        fn trust(self: &Core, account: &str, conversation: &str) -> u64;
        /// Sixty digits that both people can compare.
        fn load_safety_code(self: &Core, account: &str, conversation: &str) -> u64;
        fn take_safety_code(self: &Core, request: u64) -> String;
        /// Hands the messages that are here to the phone, where somebody has to agree in the end.
        fn back_up_for_phone(self: &Core, account: &str) -> u64;
        /// Both sides of moving the history to another computer in the same network. `address` can be empty.
        fn offer_history(self: &Core, account: &str, code: &str) -> u64;
        fn fetch_history(self: &Core, account: &str, code: &str, address: &str) -> u64;
        fn new_moving_code() -> String;
        /// Where other computers can reach this one, or empty.
        fn own_address() -> String;
        fn take_in(self: &Core, account: &str, from: &str, password: &str) -> u64;
        fn load_board(self: &Core, account: &str, group: &str) -> u64;
        fn take_board(self: &Core, request: u64) -> Vec<BoardEntry>;
        fn load_poll(self: &Core, account: &str, poll: i64) -> u64;
        fn take_poll(self: &Core, request: u64) -> PollItem;
        fn create_poll(
            self: &Core,
            account: &str,
            group: &str,
            question: &str,
            options: Vec<String>,
            rules: PollRulesItem,
        ) -> u64;
        /// Chooses exactly these answers, or none.
        fn vote(self: &Core, account: &str, group: &str, poll: i64, options: Vec<i64>) -> u64;
        fn add_poll_option(
            self: &Core,
            account: &str,
            group: &str,
            poll: i64,
            text: &str,
            chosen: Vec<i64>,
        ) -> u64;
        fn close_poll(self: &Core, account: &str, group: &str, poll: i64) -> u64;
        fn share_poll(self: &Core, account: &str, group: &str, poll: i64) -> u64;
        /// A new one if `note` is empty.
        fn save_note(self: &Core, account: &str, group: &str, note: &str, text: &str) -> u64;
        fn remove_note(self: &Core, account: &str, group: &str, note: &str) -> u64;
        fn load_reminders(self: &Core, account: &str, conversation: &str) -> u64;
        fn create_reminder(
            self: &Core,
            account: &str,
            conversation: &str,
            title: &str,
            start_ms: i64,
            repeat: u8,
        ) -> u64;
        fn change_reminder(
            self: &Core,
            account: &str,
            conversation: &str,
            id: &str,
            title: &str,
            start_ms: i64,
            repeat: u8,
        ) -> u64;
        fn answer_reminder(
            self: &Core,
            account: &str,
            conversation: &str,
            id: &str,
            comes: bool,
        ) -> u64;
        fn remove_reminder(self: &Core, account: &str, conversation: &str, id: &str) -> u64;
        fn take_reminders(self: &Core, request: u64) -> Vec<ReminderItem>;
        fn load_reminder_answers(self: &Core, account: &str, id: &str) -> u64;
        fn take_reminder_answers(self: &Core, request: u64) -> ReminderAnswers;
        /// Done as soon as it has begun. `call_state` tells how it goes on.
        fn start_call(self: &Core, account: &str, person: &str, shows: bool) -> u64;
        /// Calls these people of a group.
        fn start_group_call(
            self: &Core,
            account: &str,
            group: &str,
            people: Vec<String>,
            shows: bool,
        ) -> u64;
        /// How somebody there looks in a recording while they are not seen, and their name. Four bytes for each pixel.
        fn dress_partner(self: &Core, partner: u32, card: PictureItem, label: PictureItem);
        /// Asks further people of the group into the call that goes on.
        fn add_to_call(self: &Core, people: Vec<String>);
        /// Like `take_call_picture`, of somebody in the call of a group.
        fn take_partner_picture(self: &Core, partner: u32) -> PictureItem;
        fn call_state(self: &Core) -> CallItem;
        /// Everybody who waits for us to pick up, also while a call goes on.
        fn ringing_calls(self: &Core) -> Vec<CallItem>;
        /// Picks up one of these. A call that goes on ends before that.
        fn pick_call(self: &Core, number: u64);
        fn decline_call(self: &Core, number: u64);
        /// The picture of the other side to be seen now, or none if it is still the last one.
        fn take_call_picture(self: &Core) -> PictureItem;
        /// The same of our own.
        fn take_own_picture(self: &Core) -> PictureItem;
        /// Switches our camera on or off. The first time, this fetches OpenH264 from Cisco.
        fn show_in_call(self: &Core, shows: bool);
        /// Shows a screen instead, counted from 0 and at this place in its own pixels.
        fn show_screen_in_call(self: &Core, index: i32, x: i32, y: i32, width: i32, height: i32);
        /// How much room the pictures of each account may take.
        fn limit_pictures(self: &Core, megabytes: u32);
        /// Whether pictures for this account are fetched as soon as they arrive.
        fn fetch_ahead(self: &Core, account: &str, ahead: bool);
        /// Whether calls to this account ring here, or only on the phone.
        fn take_calls(self: &Core, account: &str, are_taken: bool);
        /// Whether calls in groups ring here.
        fn take_group_calls(self: &Core, are_taken: bool);
        /// What is plugged in.
        fn find_devices(self: &Core) -> u64;
        fn take_devices(self: &Core, request: u64) -> Vec<DeviceItem>;
        /// Uses this one from now on, or the one that the system prefers if it is empty or not there.
        fn choose_device(self: &Core, sort: DeviceSort, id: &str);
        /// Cisco wants that the person can switch it off.
        fn allow_openh264(self: &Core, is_allowed: bool);
        /// Keeps the call in this file, whose name still needs an ending, or ends that if it is empty.
        fn tape_call(self: &Core, base: &str);
        fn accept_call(self: &Core);
        /// Also gives up or declines.
        fn hang_up_call(self: &Core);
        fn mute_call(self: &Core, muted: bool);
        fn hold_call(self: &Core, held: bool);
        /// Forgets one that is over.
        fn dismiss_call(self: &Core);
        /// All three are collected with `take_pins`.
        fn load_pins(self: &Core, account: &str, conversation: &str) -> u64;
        /// `words` are read above the conversation.
        fn pin_message(
            self: &Core,
            account: &str,
            conversation: &str,
            local_id: i64,
            words: &str,
        ) -> u64;
        /// A note, or else a poll, by its id on the board.
        fn pin_item(
            self: &Core,
            account: &str,
            conversation: &str,
            is_poll: bool,
            item: &str,
        ) -> u64;
        fn pin_first(self: &Core, account: &str, conversation: &str, pin: &str) -> u64;
        fn release_pin(self: &Core, account: &str, conversation: &str, pin: &str) -> u64;
        fn take_pins(self: &Core, request: u64) -> Vec<PinItem>;
        /// Where the message is that is quoted or pinned. Collected with `take_place`.
        fn find_original(
            self: &Core,
            account: &str,
            conversation: &str,
            server_id: &str,
            client_id: &str,
        ) -> u64;
        /// 0 if it was not found.
        fn take_place(self: &Core, request: u64) -> i64;
        /// All three are collected with `take_quick_messages`.
        fn load_quick_messages(self: &Core, account: &str) -> u64;
        /// A new one if `id` is 0.
        fn save_quick_message(
            self: &Core,
            account: &str,
            id: i64,
            keyword: &str,
            text: &str,
        ) -> u64;
        fn remove_quick_message(self: &Core, account: &str, id: i64) -> u64;
        fn take_quick_messages(self: &Core, request: u64) -> Vec<QuickItem>;
        /// Something that never changes, whose SHA-256 is `sum`.
        fn load_exactly(self: &Core, account: &str, url: &str, sum: &str) -> u64;
        fn take_bytes(self: &Core, request: u64) -> Vec<u8>;
        fn load_bank_card(self: &Core, account: &str, url: &str) -> u64;
        fn take_bank_card(self: &Core, request: u64) -> BankCardItem;
        /// A PNG of the code with which money is sent to an account, or nothing.
        fn account_code(bin: &str, number: &str) -> Vec<u8>;
        fn load_account_settings(self: &Core, account: &str) -> u64;
        fn change_setting(self: &Core, account: &str, name: &str, value: i64) -> u64;
        fn take_account_settings(self: &Core, request: u64) -> AccountSettingsItem;
        fn sign_out(self: &Core, account: &str) -> u64;
        fn reopen(self: &Core, account: &str) -> u64;
        fn delete_data(self: &Core, account: &str) -> u64;

        fn conversations(self: &Core, account: &str) -> Vec<ConversationItem>;
        fn labels(self: &Core, account: &str) -> Vec<LabelItem>;
        fn contacts(self: &Core, account: &str) -> Vec<ContactItem>;
        fn message_window(self: &Core, account: &str, conversation: &str) -> Vec<MessageItem>;
        fn take_changes(self: &Core) -> Vec<ChangeItem>;
        fn load_picture(self: &Core, account: &str, url: &str, frame: FrameItem) -> u64;
        fn take_picture(self: &Core, request: u64) -> PictureItem;
        /// Reads what is written in a picture.
        fn load_words(self: &Core, account: &str, url: &str) -> u64;
        fn take_words(self: &Core, request: u64) -> Vec<WordItem>;
        /// Nobody looks at pictures any more, so what reads them can go.
        fn close_eyes(self: &Core);
        fn save_file(self: &Core, account: &str, url: &str, folder: &str, name: &str) -> u64;
        /// Empty if there is none.
        fn take_path(self: &Core, request: u64) -> String;
        fn progress(self: &Core, request: u64) -> TransferItem;
        fn cancel(self: &Core, request: u64);
        fn open_conversation(self: &Core, account: &str, conversation: &str) -> u64;
        /// Like `open_conversation`, but at a certain message.
        fn open_at(self: &Core, account: &str, conversation: &str, local_id: i64) -> u64;
        /// `within` is a conversation, or empty for all.
        fn search(self: &Core, account: &str, words: &str, within: &str) -> u64;
        fn take_hits(self: &Core, request: u64) -> Vec<HitItem>;
        /// The newest first.
        fn load_shared(
            self: &Core,
            account: &str,
            conversation: &str,
            what: Shared,
            limit: usize,
        ) -> u64;
        fn take_shared(self: &Core, request: u64) -> Vec<MessageItem>;
        fn measure_pictures(self: &Core, account: &str) -> u64;
        fn take_size(self: &Core, request: u64) -> u64;
        fn clear_pictures(self: &Core, account: &str) -> u64;
        fn load_older(self: &Core, account: &str, conversation: &str) -> u64;
        fn load_newer(self: &Core, account: &str, conversation: &str) -> u64;
        fn run_test_hook(self: &Core, hook: TestHook) -> u64;
    }
}

/// By the numbers that the interface uses.
const REPEATS: [Repeat; 4] = [
    Repeat::Never,
    Repeat::Daily,
    Repeat::Weekly,
    Repeat::Monthly,
];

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
    keys_in_file: bool,
    #[cfg(feature = "test-hooks")]
    server: Option<im_testserver::TestServer>,
}

fn new_demo_core(
    waker: UniquePtr<ffi::UiWaker>,
    conversations: u32,
    messages: u32,
) -> Result<Box<Core>, &'static str> {
    start(waker, |waker| {
        let engine = Engine::demo(waker, conversations as usize, messages as usize);
        Ok(Core::new(engine, false))
    })
}

fn note_trouble(what: &str) {
    log::warn!(target: "im_interface", "{what}");
}

fn new_moving_code() -> String {
    Engine::new_moving_code()
}

fn own_address() -> String {
    Engine::own_address()
}

fn new_core(
    waker: UniquePtr<ffi::UiWaker>,
    data_dir: &str,
    service: &str,
) -> Result<Box<Core>, &'static str> {
    start(waker, |waker| {
        let folder = Path::new(data_dir);
        keep_log(&folder.join("log.txt"));
        let (config, keys_in_file) = EngineConfig::standard(folder, service);
        Ok(Core::new(Engine::new(config, waker)?, keys_in_file))
    })
}

#[cfg(feature = "test-hooks")]
fn new_fake_core(
    waker: UniquePtr<ffi::UiWaker>,
    data_dir: &str,
) -> Result<Box<Core>, &'static str> {
    start(waker, |waker| fake::start(waker, Path::new(data_dir)))
}

#[cfg(not(feature = "test-hooks"))]
fn new_fake_core(_: UniquePtr<ffi::UiWaker>, _: &str) -> Result<Box<Core>, &'static str> {
    Err("not in this build")
}

fn start(
    waker: UniquePtr<ffi::UiWaker>,
    run: impl FnOnce(Arc<dyn Waker>) -> Result<Core, ErrorCode>,
) -> Result<Box<Core>, &'static str> {
    log_panics_without_their_message();
    if waker.is_null() {
        return Err("no waker");
    }
    match guard(|| run(Arc::new(QtWaker(waker)))) {
        Some(Ok(core)) => Ok(Box::new(core)),
        _ => Err("the engine could not start"),
    }
}

impl Core {
    fn new(engine: Engine, keys_in_file: bool) -> Self {
        Self {
            engine: Arc::new(engine),
            keys_in_file,
            #[cfg(feature = "test-hooks")]
            server: None,
        }
    }

    fn keys_in_file(&self) -> bool {
        self.keys_in_file
    }

    fn accounts(&self) -> Vec<ffi::AccountItem> {
        guard(|| {
            let accounts = self.engine.account_infos().into_iter();
            accounts.map(account_item).collect()
        })
        .unwrap_or_default()
    }

    fn start_login(&self, renew: &str) -> LoginId {
        guard(|| self.engine.start_login(renew.parse().ok().as_ref())).unwrap_or_default()
    }

    fn start_password_login(&self, phone: &str, password: &str, renew: &str) -> LoginId {
        guard(|| {
            let who = PhoneLogin::new(phone, password.to_owned());
            let renew = renew.parse().ok();
            self.engine.start_password_login(who, renew.as_ref())
        })
        .unwrap_or_default()
    }

    fn start_password_reset(&self, phone: &str, renew: &str) -> LoginId {
        guard(|| {
            let renew = renew.parse().ok();
            self.engine.start_password_reset(phone, renew.as_ref())
        })
        .unwrap_or_default()
    }

    fn answer_login(&self, id: LoginId, letters: &str) {
        guard(|| self.engine.answer_login(id, letters.to_owned()));
    }

    fn login(&self, id: LoginId) -> ffi::LoginItem {
        let mut item = login_item(guard(|| self.engine.login_state(id)).flatten());
        let account = guard(|| self.engine.login_account(id)).flatten();
        item.account = account.map(|id| id.to_string()).unwrap_or_default();
        item
    }

    fn cancel_login(&self, id: LoginId) {
        guard(|| self.engine.cancel_login(id));
    }

    #[allow(clippy::too_many_arguments)] // Bundling them would only move the list elsewhere.
    fn send_text(
        &self,
        account: &str,
        conversation: &str,
        text: &str,
        reply_to: i64,
        mentions: Vec<ffi::MentionItem>,
        styles: Vec<ffi::StyleItem>,
        due_ms: i64,
    ) -> RequestId {
        let mentions = named(mentions);
        let styles = styles.into_iter().map(|style| Style {
            start: style.start,
            length: style.length,
            look: style.look,
        });
        let styles = styles.collect();
        let reply_to = Some(reply_to).filter(|id| *id != 0);
        self.command(account, conversation, |engine, account, id| {
            let text = text.to_owned();
            if due_ms > 0 {
                engine.send_later(account, id, text, mentions, styles, due_ms)
            } else {
                engine.send_styled(account, id, text, reply_to, mentions, styles)
            }
        })
    }

    fn preview_link(&self, account: &str, link: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.preview_link(account, link)
        })
    }

    fn take_link(&self, request: RequestId) -> ffi::LinkItem {
        let page = guard(|| self.engine.take_link(request)).flatten();
        page.map_or_else(ffi::LinkItem::default, |page| ffi::LinkItem {
            url: page.url,
            title: page.title,
            description: page.description,
            site: page.site,
            picture: page.picture,
        })
    }

    fn send_link(
        &self,
        account: &str,
        conversation: &str,
        text: &str,
        mentions: Vec<ffi::MentionItem>,
        page: ffi::LinkItem,
    ) -> RequestId {
        let page = LinkPreview {
            url: page.url,
            title: page.title,
            description: page.description,
            site: page.site,
            picture: page.picture,
        };
        self.command(account, conversation, |engine, account, id| {
            engine.send_link(account, id, text.to_owned(), named(mentions), page)
        })
    }

    fn load_later(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::load_later)
    }

    fn take_later(&self, request: RequestId) -> Vec<ffi::LaterItem> {
        let later = guard(|| self.engine.take_later(request)).flatten();
        let items = later.unwrap_or_default().into_iter();
        let items = items.map(|one| ffi::LaterItem {
            id: one.id,
            due_ms: one.due_ms,
            text: one.content.body,
            missed: one.missed,
        });
        items.collect()
    }

    fn send_later_now(&self, account: &str, id: i64) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.send_later_now(account, id)
        })
    }

    fn remove_later(&self, account: &str, id: i64) -> RequestId {
        self.account_command(account, |engine, account| engine.remove_later(account, id))
    }

    fn send_files(
        &self,
        account: &str,
        conversation: &str,
        paths: Vec<String>,
        words: &str,
    ) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            let paths = paths.into_iter().map(Into::into).collect();
            engine.send_files(account, id, paths, words.to_owned())
        })
    }

    fn sending_progress(&self, account: &str, local_id: i64) -> ffi::TransferItem {
        let progress = guard(|| {
            self.engine
                .sending_progress(&account.parse().ok()?, local_id)
        });
        let (done, all) = progress.flatten().unwrap_or_default();
        ffi::TransferItem { done, all }
    }

    fn cancel_sending(&self, account: &str, local_id: i64) {
        guard(|| {
            if let Ok(account) = account.parse() {
                self.engine.cancel_sending(&account, local_id);
            }
        });
    }

    fn send_sticker(
        &self,
        account: &str,
        conversation: &str,
        id: u32,
        category: u32,
        style: u32,
    ) -> RequestId {
        let sticker = StickerId {
            id,
            category,
            style,
        };
        self.command(account, conversation, |engine, account, to| {
            engine.send_sticker(account, to, sticker)
        })
    }

    fn translate(&self, account: &str, local_id: i64, part: &str, into: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.translate(account, local_id, part, into)
        })
    }

    fn take_translation(&self, request: RequestId) -> String {
        let text = guard(|| self.engine.take_translation(request)).flatten();
        text.unwrap_or_default()
    }

    fn load_gifs(&self, account: &str, words: &str, from: u32) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.load_gifs(account, words, from as usize)
        })
    }

    fn take_gifs(&self, request: RequestId) -> ffi::GifPage {
        let found = guard(|| self.engine.take_gifs(request)).flatten();
        let (gifs, more) = found.unwrap_or_default();
        let gifs = gifs.into_iter().map(|gif| ffi::GifItem {
            url: gif.url,
            preview: gif.preview,
            width: gif.width,
            height: gif.height,
        });
        ffi::GifPage {
            gifs: gifs.collect(),
            more,
        }
    }

    fn load_gif_topics(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_gif_topics)
    }

    fn take_gif_topics(&self, request: RequestId) -> Vec<ffi::GifTopicItem> {
        let topics = guard(|| self.engine.take_gif_topics(request)).flatten();
        let topics = topics.unwrap_or_default().into_iter();
        let topics = topics.map(|topic| ffi::GifTopicItem {
            name: topic.name,
            english: topic.english,
            words: topic.words,
        });
        topics.collect()
    }

    fn send_gif(&self, account: &str, conversation: &str, gif: ffi::GifItem) -> RequestId {
        let gif = Gif {
            url: gif.url,
            preview: gif.preview,
            width: gif.width,
            height: gif.height,
        };
        self.command(account, conversation, |engine, account, to| {
            engine.send_gif(account, to, gif)
        })
    }

    fn find_person(&self, account: &str, phone: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.find_person(account, phone)
        })
    }

    fn load_person(&self, account: &str, id: &str) -> RequestId {
        self.account_command(account, |engine, account| engine.load_person(account, id))
    }

    fn load_profile(&self, account: &str, id: &str) -> RequestId {
        self.account_command(account, |engine, account| engine.load_profile(account, id))
    }

    fn load_me(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_me)
    }

    fn change_who_i_am(
        &self,
        account: &str,
        name: &str,
        birthday: &str,
        gender: ffi::Gender,
    ) -> RequestId {
        let change = OwnChange::Who {
            name: name.into(),
            birthday: birthday.into(),
            gender: match gender {
                ffi::Gender::Male => Gender::Male,
                ffi::Gender::Female => Gender::Female,
                _ => Gender::Unknown,
            },
        };
        self.account_command(account, |engine, account| engine.change_me(account, change))
    }

    fn change_about_me(&self, account: &str, words: &str) -> RequestId {
        let change = OwnChange::About(words.into());
        self.account_command(account, |engine, account| engine.change_me(account, change))
    }

    fn change_my_picture(&self, account: &str, jpeg: &[u8], side: u32) -> RequestId {
        let change = OwnChange::Picture(jpeg.to_vec(), side);
        self.account_command(account, |engine, account| engine.change_me(account, change))
    }

    fn use_my_picture(&self, account: &str, id: &str) -> RequestId {
        let change = OwnChange::PictureAgain(id.into());
        self.account_command(account, |engine, account| engine.change_me(account, change))
    }

    fn forget_my_picture(&self, account: &str, id: &str) -> RequestId {
        let change = OwnChange::ForgetPicture(id.into());
        self.account_command(account, |engine, account| engine.change_me(account, change))
    }

    fn load_my_pictures(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_my_pictures)
    }

    fn take_my_pictures(&self, request: RequestId) -> Vec<ffi::OwnPictureItem> {
        let pictures = guard(|| self.engine.take_my_pictures(request)).flatten();
        let pictures = pictures.unwrap_or_default().into_iter();
        pictures
            .map(|one| ffi::OwnPictureItem {
                id: one.id,
                url: one.url,
            })
            .collect()
    }

    fn take_person(&self, request: RequestId) -> ffi::PersonItem {
        let person = guard(|| self.engine.take_person(request))
            .flatten()
            .flatten();
        person_item(&person.unwrap_or_default(), "", false)
    }

    fn load_presence(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_presence)
    }

    fn take_presence(&self, request: RequestId) -> Vec<ffi::PresenceItem> {
        let seen = guard(|| self.engine.take_presence(request)).flatten();
        let seen = seen.unwrap_or_default().into_iter();
        seen.map(|(id, seen_ms)| ffi::PresenceItem { id, seen_ms })
            .collect()
    }

    fn load_blocked(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_blocked)
    }

    fn load_friend_requests(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_friend_requests)
    }

    fn take_friend_requests(&self, request: RequestId) -> Vec<ffi::PersonItem> {
        let requests = guard(|| self.engine.take_friend_requests(request)).flatten();
        let requests = requests.unwrap_or_default();
        let items = |list: &[FriendRequest], received| {
            let items = list.iter();
            let items = items.map(|one| person_item(&one.person, &one.message, received));
            items.collect::<Vec<_>>()
        };
        let suggested = requests.suggested.iter().map(|one| ffi::PersonItem {
            suggestion: format!("{} {}", one.source, one.kind),
            ..person_item(&one.person, "", false)
        });
        [
            items(&requests.received, true),
            items(&requests.sent, false),
            suggested.collect(),
        ]
        .concat()
    }

    fn befriend(&self, account: &str, id: &str, deed: ffi::FriendDeed, words: &str) -> RequestId {
        let act = match deed {
            ffi::FriendDeed::Ask => FriendAct::Ask(words.into()),
            ffi::FriendDeed::TakeBack => FriendAct::TakeBack,
            ffi::FriendDeed::Accept => FriendAct::Accept,
            ffi::FriendDeed::Reject => FriendAct::Reject,
            ffi::FriendDeed::Remove => FriendAct::Remove,
            ffi::FriendDeed::Block => FriendAct::Block,
            ffi::FriendDeed::Unblock => FriendAct::Unblock,
            ffi::FriendDeed::Rename => FriendAct::Rename(words.into()),
            ffi::FriendDeed::BlockOfficial => FriendAct::BlockOfficial,
            ffi::FriendDeed::UnblockOfficial => FriendAct::UnblockOfficial,
            ffi::FriendDeed::Dismiss => {
                let mut numbers = words.split(' ').map(|number| number.parse().unwrap_or(-1));
                let mut next = || numbers.next().unwrap_or(-1);
                FriendAct::Dismiss {
                    source: next(),
                    kind: next(),
                }
            }
            _ => return guard(|| self.engine.reject(ErrorCode::Rejected)).unwrap_or_default(),
        };
        self.account_command(account, |engine, account| engine.befriend(account, id, act))
    }

    fn load_group(&self, account: &str, group: &str) -> RequestId {
        self.account_command(account, |engine, account| engine.load_group(account, group))
    }

    fn look_at_link(&self, account: &str, link: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.look_at_link(account, link)
        })
    }

    fn take_group(&self, request: RequestId) -> ffi::GroupItem {
        let group = guard(|| self.engine.take_group(request)).flatten();
        group_item(&group.unwrap_or_default())
    }

    fn group_act(
        &self,
        account: &str,
        group: &str,
        deed: ffi::GroupDeed,
        people: Vec<String>,
        words: &str,
    ) -> RequestId {
        let one = people.first().cloned().unwrap_or_default();
        let act = match deed {
            ffi::GroupDeed::Add => GroupAct::Add(people),
            ffi::GroupDeed::Remove => GroupAct::Remove(one),
            ffi::GroupDeed::Block => GroupAct::Block(one),
            ffi::GroupDeed::Unblock => GroupAct::Unblock(one),
            ffi::GroupDeed::Rename => GroupAct::Rename(words.into()),
            ffi::GroupDeed::Promote => GroupAct::Promote(one),
            ffi::GroupDeed::Demote => GroupAct::Demote(one),
            ffi::GroupDeed::HandOver => GroupAct::HandOver(one),
            ffi::GroupDeed::Leave => GroupAct::Leave { silently: false },
            ffi::GroupDeed::LeaveSilently => GroupAct::Leave { silently: true },
            ffi::GroupDeed::Dissolve => GroupAct::Dissolve,
            ffi::GroupDeed::OpenLink => GroupAct::OpenLink,
            ffi::GroupDeed::CloseLink => GroupAct::CloseLink,
            ffi::GroupDeed::LetIn => GroupAct::Answer {
                person: one,
                yes: true,
            },
            ffi::GroupDeed::TurnAway => GroupAct::Answer {
                person: one,
                yes: false,
            },
            _ => return guard(|| self.engine.reject(ErrorCode::Rejected)).unwrap_or_default(),
        };
        self.account_command(account, |engine, account| {
            engine.group_act(account, group, act)
        })
    }

    fn set_group_setting(&self, account: &str, group: &str, setting: usize, on: bool) -> RequestId {
        self.account_command(account, |engine, account| {
            match GroupSetting::ALL.get(setting) {
                Some(setting) => engine.group_act(account, group, GroupAct::Set(*setting, on)),
                None => engine.reject(ErrorCode::Rejected),
            }
        })
    }

    fn set_group_picture(&self, account: &str, group: &str, jpeg: &[u8]) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.group_act(account, group, GroupAct::SetPicture(jpeg.to_vec()))
        })
    }

    fn create_group(&self, account: &str, name: &str, people: Vec<String>) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.create_group(account, name, &people)
        })
    }

    fn take_created(&self, request: RequestId) -> String {
        let id = guard(|| self.engine.take_created(request)).flatten();
        id.map(|id| key(&id)).unwrap_or_default()
    }

    fn load_invitations(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_invitations)
    }

    fn take_invitations(&self, request: RequestId) -> Vec<ffi::InvitationItem> {
        let list = guard(|| self.engine.take_invitations(request)).flatten();
        let list = list.unwrap_or_default().into_iter();
        let items = list.map(|one| ffi::InvitationItem {
            group: one.group,
            name: one.name,
            avatar: one.avatar,
            by: one.by,
            waits: one.waits,
        });
        items.collect()
    }

    fn answer_invitation(&self, account: &str, group: &str, yes: bool) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.answer_invitation(account, group, yes)
        })
    }

    fn join_group(&self, account: &str, link: &str) -> RequestId {
        self.account_command(account, |engine, account| engine.join_group(account, link))
    }

    fn forward(&self, account: &str, local_ids: Vec<i64>, conversations: Vec<String>) -> RequestId {
        self.account_command(account, |engine, account| {
            match conversations.iter().map(|key| parse_key(key)).collect() {
                Some(to) => engine.forward(account, local_ids, to),
                None => engine.reject(ErrorCode::NotFound),
            }
        })
    }

    fn send_contact(&self, account: &str, conversation: &str, person: &str) -> RequestId {
        self.command(account, conversation, |engine, account, to| {
            engine.send_contact(account, to, person)
        })
    }

    fn load_sticker_packs(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_sticker_packs)
    }

    fn take_sticker_packs(&self, request: RequestId) -> Vec<ffi::StickerPackItem> {
        let packs = guard(|| self.engine.take_sticker_packs(request)).flatten();
        let packs = packs.unwrap_or_default().into_iter();
        packs
            .map(|pack| ffi::StickerPackItem {
                id: pack.id,
                name: pack.name,
                icon: pack.icon,
            })
            .collect()
    }

    fn load_stickers(
        &self,
        account: &str,
        source: ffi::StickerSource,
        pack: u32,
        words: &str,
    ) -> RequestId {
        let choice = match source {
            ffi::StickerSource::Pack => StickerChoice::Pack(pack),
            ffi::StickerSource::Words => StickerChoice::Words(words.to_owned()),
            ffi::StickerSource::Fitting => StickerChoice::Fitting(words.to_owned()),
            _ => StickerChoice::Recent,
        };
        self.account_command(account, |engine, account| {
            engine.load_stickers(account, choice)
        })
    }

    fn take_stickers(&self, request: RequestId) -> Vec<ffi::StickerItem> {
        let stickers = guard(|| self.engine.take_stickers(request)).flatten();
        let stickers = stickers.unwrap_or_default().into_iter();
        stickers
            .map(|sticker| ffi::StickerItem {
                id: sticker.id,
                category: sticker.category,
                style: sticker.style,
                url: sticker_url(sticker.id),
            })
            .collect()
    }

    fn react(&self, account: &str, local_id: i64, icon: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.react(account, local_id, icon)
        })
    }

    fn recall(&self, account: &str, local_ids: Vec<i64>) -> RequestId {
        self.account_command(account, |engine, account| engine.recall(account, local_ids))
    }

    fn bring_back(&self, account: &str, local_ids: Vec<i64>) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.bring_back(account, local_ids)
        })
    }

    fn hide(&self, account: &str, local_ids: Vec<i64>) -> RequestId {
        self.account_command(account, |engine, account| engine.hide(account, local_ids))
    }

    fn retry_send(&self, account: &str, local_id: i64) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.retry_send(account, local_id)
        })
    }

    fn mark_read(&self, account: &str, conversation: &str, tell: bool) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            engine.mark_read(account, id, tell)
        })
    }

    fn set_pinned(&self, account: &str, conversation: &str, pinned: bool) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            engine.set_pinned(account, id, pinned)
        })
    }

    fn set_marked(&self, account: &str, conversation: &str, marked: bool) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            engine.set_marked(account, id, marked)
        })
    }

    fn set_hidden(&self, account: &str, conversation: &str, hidden: bool) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            engine.set_hidden(account, id, hidden)
        })
    }

    fn set_hidden_pin(&self, account: &str, old: &str, fresh: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.set_hidden_pin(account, old, fresh)
        })
    }

    #[allow(clippy::unused_self)] // There is one log, but the interface only knows the core.
    fn limit_log(&self, days: u32, megabytes: u32) {
        guard(|| im_engine::limit_log(im_engine::LogLimits { days, megabytes }));
    }

    fn has_two_boxes(&self, account: &str) -> bool {
        let account = account.parse().ok();
        account.is_some_and(|account| self.engine.has_two_boxes(&account))
    }

    fn set_two_boxes(&self, account: &str, on: bool) -> RequestId {
        self.account_command(account, |engine, account| engine.set_two_boxes(account, on))
    }

    fn set_aside(&self, account: &str, conversation: &str, is_aside: bool) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            engine.set_aside(account, id, is_aside)
        })
    }

    fn has_hidden_pin(&self, account: &str) -> bool {
        let account = account.parse().ok();
        account.is_some_and(|account| self.engine.has_hidden_pin(&account))
    }

    fn opens_hidden(&self, account: &str, digits: &str) -> bool {
        let account = account.parse().ok();
        account.is_some_and(|account| self.engine.opens_hidden(&account, digits))
    }

    fn set_lifetime(&self, account: &str, conversation: &str, lifetime_ms: i64) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            engine.set_lifetime(account, id, lifetime_ms)
        })
    }

    fn clear_conversation(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::clear_conversation)
    }

    fn save_label(&self, account: &str, id: i64, name: &str, color: &str) -> RequestId {
        let (name, color) = (name.trim().to_owned(), color.to_owned());
        let change = if id == 0 {
            LabelChange::Create { name, color }
        } else {
            LabelChange::Edit(Label { id, name, color })
        };
        self.account_command(account, |engine, account| {
            engine.change_label(account, change)
        })
    }

    fn remove_label(&self, account: &str, id: i64) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.change_label(account, LabelChange::Remove(id))
        })
    }

    fn mute(&self, account: &str, conversation: &str, seconds: i64) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            engine.mute(account, id, seconds)
        })
    }

    fn set_label(&self, account: &str, conversation: &str, label: i64) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            engine.set_label(account, id, (label != 0).then_some(label))
        })
    }

    fn tell_typing(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::tell_typing)
    }

    fn load_members(&self, account: &str, group: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.load_members(account, group)
        })
    }

    fn take_members(&self, request: RequestId) -> Vec<ffi::ContactItem> {
        let members = guard(|| self.engine.take_members(request)).flatten();
        members
            .unwrap_or_default()
            .iter()
            .map(contact_item)
            .collect()
    }

    fn play_voice(&self, account: &str, url: &str) -> RequestId {
        self.account_command(account, |engine, account| engine.play_voice(account, url))
    }

    fn take_peaks(&self, request: RequestId) -> Vec<u8> {
        let peaks = guard(|| self.engine.take_peaks(request)).flatten();
        peaks.unwrap_or_default()
    }

    fn voice_state(&self) -> ffi::VoiceItem {
        let state = guard(|| self.engine.voice_state()).unwrap_or_default();
        ffi::VoiceItem {
            url: state.name,
            playing: state.playing,
            position_ms: state.position_ms,
            duration_ms: state.duration_ms,
        }
    }

    fn pause_voice(&self) {
        guard(|| self.engine.pause_voice());
    }

    fn seek_voice(&self, position_ms: u32) {
        guard(|| self.engine.seek_voice(position_ms));
    }

    fn stop_voice(&self) {
        guard(|| self.engine.stop_voice());
    }

    fn open_film(&self, account: &str, url: &str, silent: bool) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.open_film(account, url, silent)
        })
    }

    fn show_film(&self, film: RequestId) -> bool {
        guard(|| self.engine.show_film(film)).unwrap_or_default()
    }

    fn film_state(&self, film: RequestId) -> ffi::FilmItem {
        let state = guard(|| self.engine.film(film).map(|film| film.state()));
        let state = state.flatten().unwrap_or_default();
        ffi::FilmItem {
            playing: state.playing,
            waiting: state.waiting,
            position_ms: state.position_ms,
            duration_ms: state.duration_ms,
            width: state.width,
            height: state.height,
            turns: state.turns,
        }
    }

    fn take_film_picture(&self, film: RequestId) -> ffi::PictureItem {
        picture_item(guard(|| self.engine.film(film)?.take_picture()).flatten())
    }

    fn play_film(&self, film: RequestId) {
        guard(|| self.engine.film(film).inspect(|film| film.play()));
    }

    fn pause_film(&self, film: RequestId) {
        guard(|| self.engine.film(film).inspect(|film| film.pause()));
    }

    fn seek_film(&self, film: RequestId, position_ms: u32) {
        guard(|| {
            self.engine
                .film(film)
                .inspect(|film| film.seek(position_ms))
        });
    }

    fn set_film_speed(&self, film: RequestId, speed: f64) {
        guard(|| self.engine.film(film).inspect(|film| film.set_speed(speed)));
    }

    fn silence_film(&self, film: RequestId, silent: bool) {
        guard(|| {
            self.engine
                .film(film)
                .inspect(|film| film.set_silent(silent))
        });
    }

    fn close_film(&self, film: RequestId) {
        guard(|| self.engine.close_film(film));
    }

    fn has_passcode(&self) -> RequestId {
        guard(|| self.engine.has_passcode()).unwrap_or_default()
    }

    fn check_passcode(&self, code: &str) -> RequestId {
        guard(|| self.engine.check_passcode(code)).unwrap_or_default()
    }

    fn change_passcode(&self, old: &str, fresh: &str) -> RequestId {
        guard(|| self.engine.change_passcode(old, fresh)).unwrap_or_default()
    }

    fn forget_passcode(&self) -> RequestId {
        guard(|| self.engine.forget_passcode()).unwrap_or_default()
    }

    fn passcode_wait(&self) -> u32 {
        let wait = guard(|| self.engine.passcode_wait()).unwrap_or_default();
        u32::try_from(wait.as_millis().div_ceil(1000)).unwrap_or(u32::MAX)
    }

    fn start_recording(&self) -> RequestId {
        guard(|| self.engine.start_recording()).unwrap_or_default()
    }

    fn recording_state(&self) -> ffi::RecorderItem {
        let state = guard(|| self.engine.recording_state()).unwrap_or_default();
        ffi::RecorderItem {
            recording: state.recording,
            duration_ms: state.duration_ms,
            level: state.level,
            full: state.full,
        }
    }

    fn cancel_recording(&self) {
        guard(|| self.engine.cancel_recording());
    }

    fn send_recording(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::send_recording)
    }

    fn read_voice(&self, account: &str, local_id: i64) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.read_voice(account, local_id)
        })
    }

    fn look_for_update(&self, current: &str) -> RequestId {
        guard(|| self.engine.look_for_update(current)).unwrap_or_default()
    }

    fn take_release(&self, request: RequestId) -> ffi::ReleaseItem {
        let release = guard(|| self.engine.take_release(request))
            .flatten()
            .flatten();
        let (version, page) =
            release.map_or_else(Default::default, |release| (release.version, release.page));
        ffi::ReleaseItem { version, page }
    }

    fn fetch_update(&self, ending: &str, folder: &str) -> RequestId {
        guard(|| self.engine.fetch_update(ending, Path::new(folder))).unwrap_or_default()
    }

    fn bring_history(&self, account: &str, from_ms: i64) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.bring_history(account, from_ms)
        })
    }

    fn history_step(&self, account: &str) -> ffi::HistoryItem {
        let step = guard(|| self.engine.history_step(&account.parse().ok()?)).flatten();
        let (step, done, all, messages) = match step {
            None => (ffi::HistoryStep::Idle, 0, 0, 0),
            Some(TransferStep::Calling) => (ffi::HistoryStep::Calling, 0, 0, 0),
            Some(TransferStep::Asking) => (ffi::HistoryStep::Asking, 0, 0, 0),
            Some(TransferStep::Receiving {
                done,
                all,
                messages,
            }) => (ffi::HistoryStep::Receiving, done, all, messages),
        };
        ffi::HistoryItem {
            step,
            done,
            all,
            messages,
        }
    }

    fn cancel_history(&self, account: &str) {
        let _ = guard(|| {
            if let Ok(account) = account.parse() {
                self.engine.cancel_history(&account);
            }
        });
    }

    fn encrypt(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::encrypt)
    }

    fn is_doubted(&self, account: &str, conversation: &str) -> bool {
        let found = guard(|| {
            let account = account.parse().ok()?;
            let id = parse_key(conversation)?;
            Some(self.engine.is_doubted(&account, &id))
        });
        found.flatten().unwrap_or(false)
    }

    fn trust(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::trust)
    }

    fn load_safety_code(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::load_safety_code)
    }

    fn take_safety_code(&self, request: RequestId) -> String {
        let code = guard(|| self.engine.take_safety_code(request)).flatten();
        code.unwrap_or_default()
    }

    fn is_encrypted(&self, account: &str, conversation: &str) -> bool {
        let found = guard(|| {
            let account = account.parse().ok()?;
            let id = parse_key(conversation)?;
            Some(self.engine.is_encrypted(&account, &id))
        });
        found.flatten().unwrap_or(false)
    }

    fn back_up_for_phone(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::back_up_for_phone)
    }

    fn offer_history(&self, account: &str, code: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.offer_history(account, code)
        })
    }

    fn fetch_history(&self, account: &str, code: &str, address: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.fetch_history(account, code, address)
        })
    }

    fn back_up(&self, account: &str, to: &str, password: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.back_up(account, Path::new(to), password)
        })
    }

    fn take_in(&self, account: &str, from: &str, password: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.take_in(account, Path::new(from), password)
        })
    }

    fn load_board(&self, account: &str, group: &str) -> RequestId {
        self.account_command(account, |engine, account| engine.load_board(account, group))
    }

    fn take_board(&self, request: RequestId) -> Vec<ffi::BoardEntry> {
        let items = guard(|| self.engine.take_board(request)).flatten();
        let items = items.unwrap_or_default().into_iter();
        items.map(board_entry).collect()
    }

    fn load_poll(&self, account: &str, poll: i64) -> RequestId {
        self.account_command(account, |engine, account| engine.load_poll(account, poll))
    }

    fn take_poll(&self, request: RequestId) -> ffi::PollItem {
        let poll = guard(|| self.engine.take_poll(request)).flatten();
        poll_item(poll.unwrap_or_default())
    }

    fn board_act(&self, account: &str, group: &str, act: BoardAct) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.board_act(account, group, act)
        })
    }

    fn create_poll(
        &self,
        account: &str,
        group: &str,
        question: &str,
        options: Vec<String>,
        rules: ffi::PollRulesItem,
    ) -> RequestId {
        let rules = PollRules {
            several: rules.several,
            extendable: rules.extendable,
            anonymous: rules.anonymous,
            hidden: rules.hidden,
            closes_ms: rules.closes_ms,
        };
        let question = question.into();
        let act = BoardAct::CreatePoll {
            question,
            options,
            rules,
        };
        self.board_act(account, group, act)
    }

    fn vote(&self, account: &str, group: &str, poll: i64, options: Vec<i64>) -> RequestId {
        self.board_act(account, group, BoardAct::Vote { poll, options })
    }

    fn add_poll_option(
        &self,
        account: &str,
        group: &str,
        poll: i64,
        text: &str,
        chosen: Vec<i64>,
    ) -> RequestId {
        let text = text.into();
        self.board_act(account, group, BoardAct::AddOption { poll, text, chosen })
    }

    fn close_poll(&self, account: &str, group: &str, poll: i64) -> RequestId {
        self.board_act(account, group, BoardAct::ClosePoll(poll))
    }

    fn share_poll(&self, account: &str, group: &str, poll: i64) -> RequestId {
        self.board_act(account, group, BoardAct::SharePoll(poll))
    }

    fn save_note(&self, account: &str, group: &str, note: &str, text: &str) -> RequestId {
        let id = (!note.is_empty()).then(|| note.into());
        let text = text.into();
        self.board_act(account, group, BoardAct::SaveNote { id, text })
    }

    fn remove_note(&self, account: &str, group: &str, note: &str) -> RequestId {
        self.board_act(account, group, BoardAct::RemoveNote(note.into()))
    }

    fn start_call(&self, account: &str, person: &str, shows: bool) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.call(account, person, shows)
        })
    }

    fn start_group_call(
        &self,
        account: &str,
        group: &str,
        people: Vec<String>,
        shows: bool,
    ) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.call_group(account, group, people, shows)
        })
    }

    fn dress_partner(&self, partner: u32, card: ffi::PictureItem, label: ffi::PictureItem) {
        let whole = |item: ffi::PictureItem| {
            let size = item.width as usize * item.height as usize * 4;
            (size > 0 && item.pixels.len() == size).then_some(FilmPicture {
                ms: 0,
                width: item.width,
                height: item.height,
                pixels: item.pixels,
            })
        };
        if let Some((card, label)) = whole(card).zip(whole(label)) {
            guard(|| self.engine.dress_partner(partner, card, label));
        }
    }

    fn add_to_call(&self, people: Vec<String>) {
        guard(|| self.engine.add_to_call(people));
    }

    fn take_partner_picture(&self, partner: u32) -> ffi::PictureItem {
        picture_item(guard(|| self.engine.take_partner_picture(partner)).flatten())
    }

    fn call_state(&self) -> ffi::CallItem {
        call_item(guard(|| self.engine.call_state()).flatten())
    }

    fn ringing_calls(&self) -> Vec<ffi::CallItem> {
        let calls = guard(|| self.engine.ringing_calls()).unwrap_or_default();
        calls
            .into_iter()
            .map(|call| call_item(Some(call)))
            .collect()
    }

    fn pick_call(&self, number: u64) {
        guard(|| self.engine.pick_call(number));
    }

    fn decline_call(&self, number: u64) {
        guard(|| self.engine.decline_call(number));
    }

    fn take_call_picture(&self) -> ffi::PictureItem {
        picture_item(guard(|| self.engine.take_call_picture()).flatten())
    }

    fn take_own_picture(&self) -> ffi::PictureItem {
        picture_item(guard(|| self.engine.take_own_picture()).flatten())
    }

    fn show_in_call(&self, shows: bool) {
        guard(|| self.engine.show_in_call(shows));
    }

    fn show_screen_in_call(&self, index: i32, x: i32, y: i32, width: i32, height: i32) {
        let place = im_engine::ScreenPlace {
            index,
            x,
            y,
            width,
            height,
        };
        guard(|| self.engine.show_screen_in_call(place));
    }

    fn limit_pictures(&self, megabytes: u32) {
        guard(|| self.engine.limit_pictures(megabytes));
    }

    fn fetch_ahead(&self, account: &str, ahead: bool) {
        guard(|| {
            if let Ok(account) = account.parse() {
                self.engine.fetch_ahead(&account, ahead);
            }
        });
    }

    fn take_group_calls(&self, are_taken: bool) {
        guard(|| self.engine.take_group_calls(are_taken));
    }

    fn take_calls(&self, account: &str, are_taken: bool) {
        guard(|| {
            if let Ok(account) = account.parse() {
                self.engine.take_calls(&account, are_taken);
            }
        });
    }

    fn find_devices(&self) -> RequestId {
        guard(|| self.engine.find_devices()).unwrap_or_default()
    }

    fn take_devices(&self, request: RequestId) -> Vec<ffi::DeviceItem> {
        let devices = guard(|| self.engine.take_devices(request)).flatten();
        let devices = devices.unwrap_or_default().into_iter();
        let item = |(kind, device): (DeviceKind, im_engine::DeviceName)| ffi::DeviceItem {
            sort: match kind {
                DeviceKind::Microphone => ffi::DeviceSort::Microphone,
                DeviceKind::Loudspeaker => ffi::DeviceSort::Loudspeaker,
                DeviceKind::Camera => ffi::DeviceSort::Camera,
            },
            id: device.id,
            name: device.name,
        };
        devices.map(item).collect()
    }

    #[allow(clippy::unused_self)] // There is one choice, but the interface only knows the core.
    fn choose_device(&self, sort: ffi::DeviceSort, id: &str) {
        let kind = match sort {
            ffi::DeviceSort::Microphone => DeviceKind::Microphone,
            ffi::DeviceSort::Loudspeaker => DeviceKind::Loudspeaker,
            _ => DeviceKind::Camera,
        };
        guard(|| im_engine::choose_device(kind, id));
    }

    fn allow_openh264(&self, is_allowed: bool) {
        guard(|| self.engine.allow_openh264(is_allowed));
    }

    fn tape_call(&self, base: &str) {
        let base = (!base.is_empty()).then(|| base.into());
        guard(|| self.engine.tape_call(base));
    }

    fn accept_call(&self) {
        guard(|| self.engine.accept_call());
    }

    fn hang_up_call(&self) {
        guard(|| self.engine.hang_up_call());
    }

    fn mute_call(&self, muted: bool) {
        guard(|| self.engine.mute_call(muted));
    }

    fn hold_call(&self, held: bool) {
        guard(|| self.engine.hold_call(held));
    }

    fn dismiss_call(&self) {
        guard(|| self.engine.dismiss_call());
    }

    fn load_quick_messages(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_quick_messages)
    }

    fn save_quick_message(&self, account: &str, id: i64, keyword: &str, text: &str) -> RequestId {
        let message = QuickMessage {
            id,
            keyword: keyword.into(),
            text: text.into(),
        };
        self.account_command(account, |engine, account| {
            engine.save_quick_message(account, message)
        })
    }

    fn remove_quick_message(&self, account: &str, id: i64) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.remove_quick_message(account, id)
        })
    }

    fn take_quick_messages(&self, request: RequestId) -> Vec<ffi::QuickItem> {
        let messages = guard(|| self.engine.take_quick_messages(request)).flatten();
        let messages = messages.unwrap_or_default().into_iter();
        let items = messages.map(|message| ffi::QuickItem {
            id: message.id,
            keyword: message.keyword,
            text: message.text,
        });
        items.collect()
    }

    fn load_reminder_answers(&self, account: &str, id: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.load_reminder_answers(account, id)
        })
    }

    fn take_reminder_answers(&self, request: RequestId) -> ffi::ReminderAnswers {
        let said = guard(|| self.engine.take_reminder_answers(request)).flatten();
        let (yes, no) = said.unwrap_or_default();
        ffi::ReminderAnswers { yes, no }
    }

    fn load_reminders(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::load_reminders)
    }

    fn create_reminder(
        &self,
        account: &str,
        conversation: &str,
        title: &str,
        start_ms: i64,
        repeat: u8,
    ) -> RequestId {
        let repeat = REPEATS
            .get(usize::from(repeat))
            .copied()
            .unwrap_or_default();
        self.command(account, conversation, |engine, account, id| {
            engine.create_reminder(account, id, title, start_ms, repeat)
        })
    }

    fn change_reminder(
        &self,
        account: &str,
        conversation: &str,
        id: &str,
        title: &str,
        start_ms: i64,
        repeat: u8,
    ) -> RequestId {
        let repeat = REPEATS
            .get(usize::from(repeat))
            .copied()
            .unwrap_or_default();
        self.command(account, conversation, |engine, account, of| {
            engine.change_reminder(account, of, id, title, start_ms, repeat)
        })
    }

    fn answer_reminder(
        &self,
        account: &str,
        conversation: &str,
        id: &str,
        comes: bool,
    ) -> RequestId {
        self.command(account, conversation, |engine, account, of| {
            engine.answer_reminder(account, of, id, comes)
        })
    }

    fn remove_reminder(&self, account: &str, conversation: &str, id: &str) -> RequestId {
        self.command(account, conversation, |engine, account, of| {
            engine.remove_reminder(account, of, id)
        })
    }

    fn take_reminders(&self, request: RequestId) -> Vec<ffi::ReminderItem> {
        let reminders = guard(|| self.engine.take_reminders(request)).flatten();
        let reminders = reminders.unwrap_or_default().into_iter();
        let items = reminders.map(|reminder| ffi::ReminderItem {
            id: reminder.id,
            title: reminder.title,
            start_ms: reminder.start_ms,
            repeat: (0_u8..)
                .zip(REPEATS)
                .find(|(_, repeat)| *repeat == reminder.repeat)
                .map_or(0, |(number, _)| number),
            ours: reminder.ours,
            yes: reminder.yes,
            no: reminder.no,
            answer: reminder.answer.map_or(0, |comes| if comes { 1 } else { 2 }),
        });
        items.collect()
    }

    fn load_pins(&self, account: &str, conversation: &str) -> RequestId {
        self.command(account, conversation, Engine::load_pins)
    }

    fn pin_message(
        &self,
        account: &str,
        conversation: &str,
        local_id: i64,
        words: &str,
    ) -> RequestId {
        self.command(account, conversation, |engine, account, of| {
            engine.pin_message(account, of, local_id, words)
        })
    }

    fn pin_item(&self, account: &str, conversation: &str, is_poll: bool, item: &str) -> RequestId {
        let kind = if is_poll {
            PinKind::Poll
        } else {
            PinKind::Note
        };
        self.command(account, conversation, |engine, account, of| {
            engine.pin_item(account, of, kind, item)
        })
    }

    fn pin_first(&self, account: &str, conversation: &str, pin: &str) -> RequestId {
        self.command(account, conversation, |engine, account, of| {
            engine.pin_first(account, of, pin)
        })
    }

    fn release_pin(&self, account: &str, conversation: &str, pin: &str) -> RequestId {
        self.command(account, conversation, |engine, account, of| {
            engine.release_pin(account, of, pin)
        })
    }

    fn take_pins(&self, request: RequestId) -> Vec<ffi::PinItem> {
        let pins = guard(|| self.engine.take_pins(request)).flatten();
        let items = pins.unwrap_or_default().into_iter();
        let items = items.map(|pin| ffi::PinItem {
            id: pin.id,
            is_note: pin.kind == PinKind::Note,
            is_poll: pin.kind == PinKind::Poll,
            message: convert::quote_item(Some(&pin.message)),
            creator: pin.creator,
            created_ms: pin.created_ms,
        });
        items.collect()
    }

    fn find_original(
        &self,
        account: &str,
        conversation: &str,
        server_id: &str,
        client_id: &str,
    ) -> RequestId {
        self.command(account, conversation, |engine, account, of| {
            engine.find_original(account, of, server_id, client_id)
        })
    }

    fn take_place(&self, request: RequestId) -> i64 {
        let place = guard(|| self.engine.take_place(request)).flatten();
        place.unwrap_or_default()
    }

    fn load_exactly(&self, account: &str, url: &str, sum: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.load_exactly(account, url, sum)
        })
    }

    fn take_bytes(&self, request: RequestId) -> Vec<u8> {
        let bytes = guard(|| self.engine.take_bytes(request)).flatten();
        bytes.unwrap_or_default()
    }

    fn load_bank_card(&self, account: &str, url: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.load_bank_card(account, url)
        })
    }

    fn take_bank_card(&self, request: RequestId) -> ffi::BankCardItem {
        let card = guard(|| self.engine.take_bank_card(request)).flatten();
        let (card, code) = card.unwrap_or_default();
        ffi::BankCardItem {
            bank: card.bank,
            number: card.number,
            holder: card.holder,
            code,
        }
    }

    fn load_account_settings(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::load_account_settings)
    }

    fn change_setting(&self, account: &str, name: &str, value: i64) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.change_setting(account, name, value)
        })
    }

    fn take_account_settings(&self, request: RequestId) -> ffi::AccountSettingsItem {
        let settings = guard(|| self.engine.take_account_settings(request)).flatten();
        ffi::AccountSettingsItem {
            known: settings.is_some(),
            values: settings
                .into_iter()
                .flat_map(|settings| settings.0)
                .map(|(name, value)| ffi::SettingItem {
                    name: name.into(),
                    value,
                })
                .collect(),
        }
    }

    fn sign_out(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::sign_out)
    }

    fn reopen(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::reopen)
    }

    fn delete_data(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::delete_data)
    }

    fn account_command(
        &self,
        account: &str,
        run: impl FnOnce(&Engine, &AccountId) -> RequestId,
    ) -> RequestId {
        guard(|| match account.parse() {
            Ok(account) => run(&self.engine, &account),
            Err(_) => self.engine.reject(ErrorCode::NotFound),
        })
        .unwrap_or_else(|| self.engine.reject(ErrorCode::Internal))
    }

    #[cfg(feature = "test-hooks")]
    fn tell_fake_server(&self, action: &str, argument: &str) {
        if let Some(server) = &self.server {
            guard(|| fake::tell(server, action, argument)).expect("a known action");
        }
    }

    #[cfg(not(feature = "test-hooks"))]
    fn tell_fake_server(&self, _: &str, _: &str) {}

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

    fn labels(&self, account: &str) -> Vec<ffi::LabelItem> {
        guard(|| {
            let Ok(account) = account.parse() else {
                return Vec::new();
            };
            let list = self.engine.labels(&account);
            list.iter().map(label_item).collect()
        })
        .unwrap_or_default()
    }

    fn contacts(&self, account: &str) -> Vec<ffi::ContactItem> {
        guard(|| {
            let Ok(account) = account.parse() else {
                return Vec::new();
            };
            let list = self.engine.contacts(&account);
            list.iter().map(contact_item).collect()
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

    fn load_picture(&self, account: &str, url: &str, frame: ffi::FrameItem) -> RequestId {
        let frame = Frame {
            width: frame.width,
            height: frame.height,
            fill: frame.fill,
            radius: frame.radius,
        };
        self.account_command(account, |engine, account| {
            engine.load_picture(account, url, frame)
        })
    }

    fn take_picture(&self, request: RequestId) -> ffi::PictureItem {
        let picture = guard(|| self.engine.take_picture(request)).flatten();
        let (width, height, pixels) =
            picture.map_or_else(Default::default, |p| (p.width, p.height, p.pixels));
        ffi::PictureItem {
            width,
            height,
            pixels,
        }
    }

    fn load_words(&self, account: &str, url: &str) -> RequestId {
        self.account_command(account, |engine, account| engine.load_words(account, url))
    }

    fn take_words(&self, request: RequestId) -> Vec<ffi::WordItem> {
        let words = guard(|| self.engine.take_words(request)).flatten();
        let items = words.unwrap_or_default().into_iter();
        let items = items.map(|word| ffi::WordItem {
            text: word.text,
            line: word.line,
            x: word.x,
            y: word.y,
            width: word.width,
            height: word.height,
        });
        items.collect()
    }

    fn close_eyes(&self) {
        guard(|| self.engine.close_eyes());
    }

    fn save_file(&self, account: &str, url: &str, folder: &str, name: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.save_file(account, url, Path::new(folder), name)
        })
    }

    fn take_path(&self, request: RequestId) -> String {
        let path = guard(|| self.engine.take_path(request)).flatten();
        path.map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn progress(&self, request: RequestId) -> ffi::TransferItem {
        let progress = guard(|| self.engine.progress(request)).flatten();
        let (done, all) = progress.unwrap_or_default();
        ffi::TransferItem { done, all }
    }

    fn cancel(&self, request: RequestId) {
        guard(|| self.engine.cancel(request));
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

    fn open_at(&self, account: &str, conversation: &str, local_id: i64) -> RequestId {
        self.command(account, conversation, |engine, account, id| {
            engine.open_at(account, id, local_id)
        })
    }

    fn search(&self, account: &str, words: &str, within: &str) -> RequestId {
        self.account_command(account, |engine, account| {
            engine.search(account, words, parse_key(within).as_ref())
        })
    }

    fn take_hits(&self, request: RequestId) -> Vec<ffi::HitItem> {
        let hits = guard(|| self.engine.take_hits(request)).flatten();
        let hits = hits.unwrap_or_default().into_iter();
        hits.map(hit_item).collect()
    }

    fn load_shared(
        &self,
        account: &str,
        conversation: &str,
        what: ffi::Shared,
        limit: usize,
    ) -> RequestId {
        let what = match what {
            ffi::Shared::Files => Shared::Files,
            ffi::Shared::Links => Shared::Links,
            _ => Shared::Pictures,
        };
        self.account_command(account, |engine, account| match parse_key(conversation) {
            Some(id) => engine.load_shared(account, &id, what, limit),
            None => engine.reject(ErrorCode::NotFound),
        })
    }

    fn take_shared(&self, request: RequestId) -> Vec<ffi::MessageItem> {
        let rows = guard(|| self.engine.take_shared(request)).flatten();
        rows.unwrap_or_default().iter().map(message_item).collect()
    }

    fn measure_pictures(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::measure_pictures)
    }

    fn take_size(&self, request: RequestId) -> u64 {
        let size = guard(|| self.engine.take_size(request)).flatten();
        size.unwrap_or_default()
    }

    fn clear_pictures(&self, account: &str) -> RequestId {
        self.account_command(account, Engine::clear_pictures)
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
fn account_code(bin: &str, number: &str) -> Vec<u8> {
    guard(|| Engine::account_code(bin, number))
        .flatten()
        .unwrap_or_default()
}

fn named(mentions: Vec<ffi::MentionItem>) -> Vec<Mention> {
    let mentions = mentions.into_iter().map(|mention| Mention {
        user_id: mention.user_id,
        start: mention.start,
        length: mention.length,
    });
    mentions.collect()
}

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
                log::error!("internal error at {}:{}", place.file(), place.line());
            }
        }));
    });
}
