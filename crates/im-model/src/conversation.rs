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
}

/// What the user files conversations under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub id: i64,
    pub name: String,
    /// As `#rrggbb`, or empty.
    pub color: String,
}
