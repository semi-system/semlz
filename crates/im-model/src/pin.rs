use crate::Quote;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PinKind {
    #[default]
    Message,
    /// These two only in groups.
    Note,
    Poll,
}

/// Something that everyone in a conversation keeps in sight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// Of the pin, not of the message. Notes and polls have no other.
    pub id: String,
    pub kind: PinKind,
    /// `text` is what whoever pinned it saw. Of notes and polls there is nothing else.
    pub message: Quote,
    /// Who pinned it.
    pub creator: String,
    /// When, or 0.
    pub created_ms: i64,
}
