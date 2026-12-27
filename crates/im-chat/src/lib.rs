//! Messages: reading what the server sends, and sending our own.

mod bank_card;
mod board;
mod content;
mod history;
mod parse;
mod quick;
mod reactions;
pub mod realtime;
mod receipts;
mod reminders;
mod remove;
mod send;
mod stickers;
mod transfer;
mod voice;

pub use bank_card::{BankCard, parse_bank_card};
pub use board::{add_option, board, close_poll, create_poll, poll, save_note, vote};
pub use content::{parse_stored, sticker_url};
pub use history::preload;
pub use parse::parse_messages;
pub use quick::{quick_messages, remove_quick_message, save_quick_message};
pub use reactions::{parse_reactions, send_reaction};
pub use receipts::{parse_receipts, parse_typing, tell_seen, tell_typing};
pub use reminders::{create_reminder, reminders, remove_reminder};
pub use remove::{hide, recall};
pub use send::{ClientIds, Outgoing, SendOutcome, send};
pub use stickers::{search_stickers, sticker_packs, stickers_of};
pub use transfer::{Patience, Phone, PhoneNews, TransferStep};
pub use voice::{Heard, ask_what_was_said};
