//! Plain data shared by every layer. No I/O.

mod account;
mod conversation;
mod error;
mod message;

pub use account::{AccountId, ParseAccountIdError};
pub use conversation::{Contact, ConversationId, ConversationKind, ConversationSummary};
pub use error::ErrorCode;
pub use message::{MessageKind, MessageRow, MessageState};
