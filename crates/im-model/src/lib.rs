//! Plain data shared by every layer. No I/O.

mod account;
mod conversation;
mod error;
mod message;
mod reminder;

pub use account::{AccountId, ParseAccountIdError};
pub use conversation::{Contact, ConversationId, ConversationKind, ConversationSummary, Label};
pub use error::ErrorCode;
pub use message::{
    Attachment, Content, Mention, MessageKind, MessageRow, MessageState, Quote, Reached, Reaction,
    StickerId, StickerPack, Upload,
};
pub use reminder::{Reminder, Repeat};
