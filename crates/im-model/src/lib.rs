//! Plain data shared by every layer. No I/O.

mod account;
mod board;
mod conversation;
mod error;
mod gif;
mod group;
mod later;
mod link;
mod message;
mod name;
mod person;
mod pin;
mod quick;
mod reminder;

pub use account::{AccountId, ParseAccountIdError};
pub use board::{BoardItem, Note, Poll, PollOption, PollRules};
pub use conversation::{
    Arrangement, Aside, Contact, ConversationId, ConversationKind, ConversationSummary, Hidden,
    Label,
};
pub use error::ErrorCode;
pub use gif::{Gif, GifTopic};
pub use group::{GroupInfo, GroupSetting, Invitation, Member, Role};
pub use later::Later;
pub use link::LinkPreview;
pub use message::{
    Attachment, Content, END_TO_END, Mention, MessageKind, MessageRow, MessageState,
    ONLY_NUMBERED_HERE, Quote, Reached, Reaction, StickerId, StickerPack, Style, Upload, VANISHED,
};
pub use name::{OWN_NOTES, clean_name};
pub use person::{FriendRequest, FriendRequests, Gender, Person, Suggestion};
pub use pin::{Pin, PinKind};
pub use quick::QuickMessage;
pub use reminder::{Reminder, Repeat};
