//! Messages: reading what the server sends, and sending our own.

mod history;
mod parse;
pub mod realtime;
mod send;

pub use history::{group_history, preload};
pub use parse::parse_messages;
pub use send::{ClientIds, SendOutcome, send_text};
