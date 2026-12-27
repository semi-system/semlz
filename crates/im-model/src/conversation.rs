use crate::MessageKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConversationKind {
    Direct,
    Group,
}

/// People and groups have separate id spaces on the server, so the kind is part of the identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConversationId {
    pub kind: ConversationKind,
    pub remote_id: String,
}

/// Someone, or a group, that one can write to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    pub id: ConversationId,
    pub name: String,
    /// The address of a picture, or empty.
    pub avatar: String,
}

/// One row of the conversation list.
#[derive(Clone, Debug, PartialEq)]
pub struct ConversationSummary {
    pub id: ConversationId,
    pub title: String,
    /// The address of a picture, or empty.
    pub avatar: String,
    pub preview: String,
    /// Tells what to show when the preview is empty, as with a picture without words.
    pub preview_kind: MessageKind,
    /// Whether the latest message is our own, and otherwise who wrote it.
    pub preview_outgoing: bool,
    pub preview_sender: String,
    pub preview_recalled: bool,
    pub last_ts_ms: i64,
    pub unread: u32,
    /// The user wants to come back to it, whatever was read.
    pub marked: bool,
    pub pinned: bool,
    /// Until then nothing here is worth a notification. In the past if the user wants them.
    pub muted_until_ms: i64,
    pub label: Option<i64>,
    /// Only shown to someone who knows the digits.
    pub hidden: bool,
    /// Not among those that matter most: in the box "Other".
    pub aside: bool,
    /// How long new messages stay, or 0 for ever.
    pub lifetime_ms: i64,
}

/// How the user has arranged the conversations. What is `None` is not known, or stays as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arrangement {
    /// The first one belongs at the top.
    pub pinned: Option<Vec<ConversationId>>,
    /// Until when, in ms.
    pub muted: Option<Vec<(ConversationId, i64)>>,
    pub labels: Option<Vec<(Label, Vec<ConversationId>)>>,
    /// Those that the user has marked as unread.
    pub marked: Option<Vec<ConversationId>>,
    pub hidden: Option<Hidden>,
    pub aside: Option<Aside>,
    /// How long new messages stay in these, in ms.
    pub lifetimes: Option<Vec<(ConversationId, i64)>>,
}

/// The user can have two boxes for conversations, one for those that matter and one for all others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aside {
    /// Whether there are two.
    pub on: bool,
    /// Those in the other one. The server keeps them even while there is only one.
    pub conversations: Vec<ConversationId>,
}

/// Conversations that only show to someone who knows four digits.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Hidden {
    /// The digits as the server keeps them, see docs/protocol/messages.md. Empty if there are none.
    pub pin: String,
    pub conversations: Vec<ConversationId>,
}

/// It takes no time to find the digits, so they are not for any log.
impl std::fmt::Debug for Hidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Hidden({} conversations)", self.conversations.len())
    }
}

/// What the user files conversations under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub id: i64,
    pub name: String,
    /// As `#rrggbb`, or empty.
    pub color: String,
}
