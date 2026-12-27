//! Messages: reading what the server sends, and sending our own.

mod content;
mod history;
mod parse;
mod reactions;
pub mod realtime;
mod remove;
mod send;
mod stickers;

pub use content::{parse_stored, sticker_url};
pub use history::{group_history, preload};
pub use parse::parse_messages;
pub use reactions::{parse_reactions, send_reaction};
pub use remove::{hide, recall};
pub use send::{ClientIds, Outgoing, SendOutcome, send};
pub use stickers::{search_stickers, sticker_packs, stickers_of};
