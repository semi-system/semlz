//! Plain data shared by every layer. No I/O.

mod account;
mod conversation;
mod error;
mod message;
mod name;
mod reminder;

pub use account::{AccountId, ParseAccountIdError};
pub use conversation::{Contact, ConversationId, ConversationKind, ConversationSummary, Label};
pub use error::ErrorCode;
pub use message::{
    Attachment, Content, END_TO_END, Mention, MessageKind, MessageRow, MessageState, Quote,
    Reached, Reaction, StickerId, StickerPack, Style, Upload,
};
pub use name::{OWN_NOTES, clean_name};
pub use reminder::{Reminder, Repeat};
