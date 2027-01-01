//! Messages: reading what the server sends, and sending our own.

mod android;
mod bank_card;
mod board;
mod calls;
mod content;
pub mod encrypted;
mod gifs;
mod group_news;
mod history;
mod links;
mod parse;
mod phone_backup;
mod pins;
mod quick;
mod reactions;
pub mod realtime;
mod receipts;
mod reminders;
mod remove;
mod rooms;
mod secrets;
mod send;
mod shared;
mod stickers;
mod transfer;
mod translate;
mod voice;

pub use android::{Archives, end_archive};
pub use bank_card::{BankCard, parse_bank_card};
pub use board::{add_option, board, close_poll, create_poll, poll, save_note, share_poll, vote};
pub use calls::{
    CallNews, CallResult, Invitation, Meeting, Reach, Relay, accept_call, ask_for_call,
    confirm_call, decline_call, give_up_call, hang_up_call, invite, report_call, show_pictures,
    tell_devices, tell_of_hold, tell_of_screen, tell_ringing,
};
pub use content::{parse_stored, sticker_url};
pub use gifs::{find_gifs, gif_topics};
pub use history::preload;
pub use links::look_at_link;
pub use parse::parse_messages;
pub use phone_backup::{ForPhone, Packed, person_behind};
pub use pins::{pin, pin_item, pin_order, pins, unpin};
pub use quick::{quick_messages, remove_quick_message, save_quick_message};
pub use reactions::{parse_reactions, send_reaction};
pub use realtime::parse_calls;
pub use receipts::{parse_receipts, parse_typing, tell_seen, tell_typing};
pub use reminders::{
    answer_reminder, change_reminder, create_reminder, reminder_answers, reminders, remove_reminder,
};
pub use remove::{Recalled, hide, recall, recall_all};
pub use rooms::{
    Called, MOST_IN_ROOM, Partner, Room, add_to_room, answer_room, ask_for_room, give_up_room,
    invite_to_room, leave_room, report_room, ring_in_room, tell_room,
};
pub use secrets::Secrets;
pub use send::{ClientIds, Outgoing, SendOutcome, send};
pub use shared::shared_in_group;
pub use stickers::{search_stickers, sticker_packs, sticker_words, stickers_for, stickers_of};
pub use transfer::{Patience, Phone, PhoneNews, TransferStep};
pub use translate::translate;
pub use voice::{Heard, ask_what_was_said};
