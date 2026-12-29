#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageState {
    Sending,
    Sent,
    Failed,
    /// The request left this machine but no answer came back. Never resent automatically.
    Uncertain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MessageKind {
    #[default]
    Text,
    /// Cannot be shown. The text is empty, [`END_TO_END`] or [`VANISHED`].
    Unsupported,
    Photo,
    Sticker,
    File,
    Voice,
    Video,
    Gif,
    Link,
    /// Something happened that the service tells in words, as with a reminder.
    Notice,
    /// Someone to get to know: a name, a picture, and an address with `#uid=` and the id.
    Contact,
    /// A place, with the address of a map.
    Location,
    /// Something to be done: `name` says what, and `size` when, in ms since 1970.
    Reminder,
    /// An account at a bank. What it says is at the address.
    BankCard,
    /// Only the service can draw what it shows. In words there is only what it is.
    /// `name` is `reminder` if it says that one is due.
    Drawn,
    /// A question to a group: `size` is the number of the poll, whose answers are asked for when it is
    /// shown.
    Poll,
    /// A call that is over. The text is made of three words: `in` or `out`, `audio` or `video`, and how it ended: `took`,
    /// `missed`, `busy`, `unanswered`, `declined` or `cancelled`. `duration_ms` is how long it took.
    Call,
}

/// The text of an unsupported message that only its two devices can read.
pub const END_TO_END: &str = "end-to-end";
/// Its sender let it disappear once it was read.
pub const VANISHED: &str = "vanished";

/// What a message says, without who said it and when.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    pub kind: MessageKind,
    /// The text, the words that came with a picture, or the name of a file.
    pub body: String,
    pub attachment: Option<Attachment>,
    pub quote: Option<Quote>,
    pub mentions: Vec<Mention>,
    pub styles: Vec<Style>,
}

/// Whatever is not text. Fields that do not apply are empty or 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attachment {
    pub url: String,
    /// A small picture that stands for it.
    pub thumb: String,
    /// The name of a file, or the title of a page.
    pub name: String,
    pub size: u64,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u32,
    /// Pictures that were sent together have the same one.
    pub album: String,
    pub album_place: u32,
    pub album_count: u32,
    /// MD5 of a file, in hexadecimal digits. It takes this to pass the file on.
    pub checksum: String,
    pub sticker: Option<StickerId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StickerId {
    pub id: u32,
    pub category: u32,
    /// The server's `type`, which has to be sent back as it came.
    pub style: u32,
}

/// Stickers that belong together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StickerPack {
    pub id: u32,
    pub name: String,
    pub icon: String,
}

/// The message that is being answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quote {
    /// Of the original.
    pub kind: MessageKind,
    /// Either of the two may be empty, but not both.
    pub server_id: String,
    pub client_id: String,
    pub sender_id: String,
    pub sender_name: String,
    pub text: String,
}

/// How many people reacted with the same icon, named by the server's code for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub icon: String,
    pub count: u32,
    pub mine: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reached {
    /// Nothing is known beyond that the server has it.
    #[default]
    Server,
    Device,
    Eyes,
}

/// A name in the text that calls someone. Positions count UTF-16 units, as the server does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mention {
    /// Empty for everyone.
    pub user_id: String,
    pub start: u32,
    pub length: u32,
}

/// How a part of the text looks. Positions count UTF-16 units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    pub start: u32,
    pub length: u32,
    /// As the service writes it, separated by commas: `b`, `i`, `u`, `s`, `c_` with a colour, `f_` with a
    /// size, `lst_1` for points and `lst_2` for numbers. Whoever shows it leaves out what is unknown.
    pub look: String,
}

/// One row of an open conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageRow {
    pub local_id: i64,
    pub server_id: Option<String>,
    pub client_id: Option<u64>,
    pub sender_id: String,
    pub sender_name: String,
    /// The address of a picture, or empty.
    pub sender_avatar: String,
    pub body: String,
    pub kind: MessageKind,
    pub attachment: Option<Attachment>,
    pub quote: Option<Quote>,
    pub reactions: Vec<Reaction>,
    pub ts_ms: i64,
    pub outgoing: bool,
    pub state: MessageState,
    /// Its sender took it back. `body` is what it said, or empty if it never reached us.
    pub recalled: bool,
    /// Somebody has removed it here, and can bring it back. `body` is what it said.
    pub removed: bool,
    /// How far one of our own messages has got. In groups, how far with anybody.
    pub reached: Reached,
    /// Who has seen one of our own messages in a group, as far as they let others know.
    pub seen_by: Vec<String>,
    /// When it goes away by itself, or 0.
    pub expires_ms: i64,
    pub mentions: Vec<Mention>,
    pub styles: Vec<Style>,
}

/// Stands before the number of the sender where the server has given none, as with some messages from the
/// phone. Such a message can be shown, but others cannot be told about it.
pub const ONLY_NUMBERED_HERE: char = 'c';

impl MessageRow {
    /// Whether the server knows it, so that others can find it.
    pub fn is_at_server(&self) -> bool {
        self.id_at_server().is_some()
    }

    /// Under which the server knows it.
    pub fn id_at_server(&self) -> Option<String> {
        let id = self.server_id.clone();
        id.filter(|id| !id.starts_with(ONLY_NUMBERED_HERE))
    }
}

/// What the server said about a file that was uploaded. It takes this to send the message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Upload {
    /// Of the picture or the file.
    pub id: String,
    /// The number under which the server wants the message, if it chose one.
    pub client_id: Option<u64>,
    /// Addresses of a picture in three sizes, or of the file.
    pub url: String,
    pub best: String,
    pub thumb: String,
    /// MD5 of a file, in hexadecimal digits.
    pub checksum: String,
}
