use crate::Quote;

/// A message that everyone in a conversation keeps in sight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// Of the pin, not of the message.
    pub id: String,
    /// `text` is what whoever pinned it saw.
    pub message: Quote,
    /// Who pinned it.
    pub creator: String,
    /// When, or 0.
    pub created_ms: i64,
}
