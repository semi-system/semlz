use crate::{Content, ConversationId};

/// A text that is to be sent at a certain time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Later {
    pub id: i64,
    pub to: ConversationId,
    pub due_ms: i64,
    /// Text alone, with those who are called in it and its styles.
    pub content: Content,
    /// Its time has passed without a chance to send it. It waits for the person to decide.
    pub missed: bool,
}
