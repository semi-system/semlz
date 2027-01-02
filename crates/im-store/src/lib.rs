//! One encrypted database per account. Everything here is local; nothing knows the network.

mod backup;
mod content;
mod conversations;
mod cursors;
mod fold;
mod key;
mod later;
mod messages;
mod phone;
mod reactions;
mod receipts;
mod schema;
mod secrets;
mod workers;

#[cfg(feature = "test-support")]
pub mod testing;

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::{fmt, io};

use im_model::{
    Arrangement, Attachment, Contact, Content, ConversationId, ConversationKind,
    ConversationSummary, Label, Later, Mention, MessageKind, MessageRow, MessageState, Quote,
    StickerId, Style,
};
use rusqlite::{Connection, ErrorCode, OptionalExtension};

pub use backup::Backup;
pub use key::DbKey;
pub use messages::Shared;
pub use phone::{PhoneRow, read_phone_database};
pub use secrets::{SecretKey, SecretStep};
use workers::Workers;
use zeroize::Zeroizing;

/// Cheap to clone; all clones share the same connections. Reads do not wait for writes.
#[derive(Clone)]
pub struct Store(Arc<Mutex<Option<Arc<Workers>>>>);

/// A message as it came from the server.
#[derive(Clone, Debug)]
pub struct IncomingMessage {
    pub conversation: ConversationId,
    pub server_id: String,
    /// Chosen by whoever sent it. For our own messages, the one we chose.
    pub client_id: Option<u64>,
    pub sender_id: String,
    pub sender_name: String,
    pub body: String,
    pub kind: MessageKind,
    pub attachment: Option<Attachment>,
    pub quote: Option<Quote>,
    pub mentions: Vec<Mention>,
    pub styles: Vec<Style>,
    pub ts_ms: i64,
    pub outgoing: bool,
    /// The original, kept for messages this version cannot show.
    pub raw: Option<String>,
    /// Newly arrived, as opposed to history.
    pub live: bool,
    /// Not a message, but the wish to take one back.
    pub recalls: Option<Recalled>,
    /// After which it goes away by itself, or 0.
    pub lifetime_ms: i64,
}

/// Names a message in one or both of the usual ways.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recalled {
    pub server_id: Option<String>,
    pub client_id: Option<u64>,
}

/// Someone reacted to a message, or took back all of their reactions to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReactionEvent {
    pub conversation: ConversationId,
    /// Of the message.
    pub server_id: String,
    pub user_id: String,
    /// The server's code, or empty for taking back.
    pub icon: String,
    pub mine: bool,
    /// `None` if it was just made here and the server has not told its time.
    pub ts_ms: Option<i64>,
}

/// News about how far messages have got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub conversation: ConversationId,
    pub progress: Progress,
    /// Who, in a group.
    pub people: Vec<String>,
    /// The latest message it is about, or else its time.
    pub server_id: Option<String>,
    pub ts_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Our messages have reached a device of the other person.
    Delivered,
    /// The other person has seen them.
    Seen,
    /// We have read theirs on another device.
    ReadByUs,
}

/// How far one of the server's queues has been read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub cmd: u16,
    pub sub: u8,
    pub last_id: String,
    /// What follows is still the queue's old content, because its first reading was cut short.
    pub history: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    WrongKey,
    Corrupt,
    Busy,
    Full,
    /// Written by a newer version of the application.
    NewerSchema(u32),
    /// A message without a usable id.
    InvalidMessage,
    Closed,
    /// By whoever asked for it.
    Stopped,
    /// The history of someone else.
    OtherAccount,
    /// Only the numeric code: SQLite's texts can quote content.
    Sqlite(i32),
    Io,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "database: {self:?}")
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        let Some(sqlite) = error.sqlite_error() else {
            return Self::Io;
        };
        match sqlite.code {
            ErrorCode::NotADatabase => Self::WrongKey,
            ErrorCode::DatabaseCorrupt => Self::Corrupt,
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => Self::Busy,
            ErrorCode::DiskFull => Self::Full,
            _ => Self::Sqlite(sqlite.extended_code.into()),
        }
    }
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull => Self::Full,
            _ => Self::Io,
        }
    }
}

impl Store {
    /// Creates the database if there is none. An existing one is left untouched on failure.
    pub fn open(path: &Path, key: &DbKey) -> Result<Self, StoreError> {
        let workers = Workers::start(path, key)?;
        Ok(Self(Arc::new(Mutex::new(Some(Arc::new(workers))))))
    }

    /// Saves messages and the cursor that follows them, all or nothing. Returns the
    /// conversations that changed; messages already present change nothing.
    pub async fn apply(
        &self,
        batch: Vec<IncomingMessage>,
        cursor: Option<Cursor>,
    ) -> Result<Vec<ConversationId>, StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            let changed = messages::apply(&transaction, batch)?;
            if let Some(cursor) = cursor {
                cursors::save(&transaction, &cursor)?;
            }
            transaction.commit()?;
            Ok(changed)
        })
        .await
    }

    /// Writes everything the server knows of into one file that opens with the password. What deletes itself
    /// is left out. `goes_on` hears how many messages are done and of how many, and may end it; a file
    /// that was there stays then. Returns how many there are.
    pub async fn back_up(
        &self,
        to: &Path,
        password: &str,
        account: &str,
        goes_on: impl FnMut(u64, u64) -> bool + Send + 'static,
    ) -> Result<u64, StoreError> {
        if password.is_empty() {
            return Err(StoreError::WrongKey);
        }
        let workers = self.workers()?;
        let (to, account) = (to.to_owned(), account.to_owned());
        let password = Zeroizing::new(password.to_owned());
        // Neither what is read nor what is written has to wait for it.
        let written = tokio::task::spawn_blocking(move || {
            let here = (&*workers.path, &workers.key);
            backup::write(here, &to, &password, &account, goes_on)
        });
        written.await.unwrap_or(Err(StoreError::Closed))
    }

    /// How somebody is called here, if they are known at all.
    pub async fn name_of(&self, person: &str) -> Result<Option<String>, StoreError> {
        let person = person.to_owned();
        self.read(move |db| conversations::name_of(db, &person))
            .await
    }

    /// The ids of those who wrote with us but are no friends.
    pub async fn strangers(&self) -> Result<Vec<String>, StoreError> {
        self.read(conversations::strangers).await
    }

    /// How people look who are no friends.
    pub async fn show_faces(&self, people: Vec<Contact>) -> Result<(), StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            conversations::show_faces(&transaction, &people)?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    /// For people who have no name here yet.
    pub async fn name_unknown(&self, people: Vec<Contact>) -> Result<(), StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            conversations::name_unknown(&transaction, &people)?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    /// Adds a message we are about to send and returns its local id.
    pub async fn insert_outgoing(
        &self,
        conversation: &ConversationId,
        client_id: u64,
        content: &Content,
        ts_ms: i64,
    ) -> Result<i64, StoreError> {
        let (conversation, content) = (conversation.clone(), content.clone());
        self.write(move |db| {
            let transaction = db.transaction()?;
            let id =
                messages::insert_outgoing(&transaction, &conversation, client_id, &content, ts_ms)?;
            transaction.commit()?;
            Ok(id)
        })
        .await
    }

    /// Has no effect once the server has confirmed the message.
    pub async fn set_outgoing_state(
        &self,
        client_id: u64,
        state: MessageState,
        server_id: Option<&str>,
    ) -> Result<(), StoreError> {
        let server_id = server_id.map(str::to_owned);
        self.write(move |db| {
            let transaction = db.transaction()?;
            messages::set_outgoing_state(&transaction, client_id, state, server_id.as_deref())?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    /// The newest messages older than `before`, a time and local id. Oldest first.
    pub async fn window(
        &self,
        conversation: &ConversationId,
        before: Option<(i64, i64)>,
        limit: usize,
    ) -> Result<Vec<MessageRow>, StoreError> {
        let conversation = conversation.clone();
        self.read(move |db| messages::window(db, &conversation, before, limit))
            .await
    }

    /// The oldest messages newer than `after`, a time and local id. Oldest first.
    pub async fn window_after(
        &self,
        conversation: &ConversationId,
        after: (i64, i64),
        limit: usize,
    ) -> Result<Vec<MessageRow>, StoreError> {
        let conversation = conversation.clone();
        self.read(move |db| messages::window_after(db, &conversation, after, limit))
            .await
    }

    /// Prepares a message that did not certainly arrive for being sent again, under a new
    /// client id. `None` if there is nothing to retry.
    pub async fn retry(
        &self,
        local_id: i64,
        client_id: u64,
    ) -> Result<Option<(ConversationId, Content)>, StoreError> {
        self.write(move |db| messages::retry(db, local_id, client_id))
            .await
    }

    /// One message by its local id, and where it is.
    pub async fn message(
        &self,
        local_id: i64,
    ) -> Result<Option<(ConversationId, MessageRow)>, StoreError> {
        self.read(move |db| messages::one(db, local_id)).await
    }

    pub async fn find(
        &self,
        conversation: &ConversationId,
        server_id: &str,
    ) -> Result<Option<MessageRow>, StoreError> {
        let (conversation, server_id) = (conversation.clone(), server_id.to_owned());
        self.read(move |db| messages::by_server_id(db, &conversation, &server_id))
            .await
    }

    /// The local id of the message that an answer or a pin names. Either number may be empty.
    pub async fn original(
        &self,
        conversation: &ConversationId,
        server_id: &str,
        client_id: &str,
    ) -> Result<Option<i64>, StoreError> {
        let conversation = conversation.clone();
        let (server_id, client_id) = (server_id.to_owned(), client_id.to_owned());
        self.read(move |db| messages::original(db, &conversation, &server_id, &client_id))
            .await
    }

    pub async fn set_attachment(
        &self,
        local_id: i64,
        attachment: Attachment,
    ) -> Result<(), StoreError> {
        self.write(move |db| messages::set_attachment(db, local_id, &attachment))
            .await
    }

    /// Gives a recording the words that were said in it, so that they can be searched.
    pub async fn set_words(&self, local_id: i64, words: String) -> Result<(), StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            messages::set_words(&transaction, local_id, &words)?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    /// Marks a message as taken back and keeps what it said.
    pub async fn mark_recalled(&self, local_id: i64) -> Result<(), StoreError> {
        self.write(move |db| messages::mark_recalled(db, local_id))
            .await
    }

    /// Takes back [`Self::hide`] `None` if it was not removed.
    pub async fn bring_back(&self, local_id: i64) -> Result<Option<ConversationId>, StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            let conversation = messages::bring_back(&transaction, local_id)?;
            transaction.commit()?;
            Ok(conversation)
        })
        .await
    }

    /// Removes a message here, even if the server sends it again. It is only marked, so that it can be brought back. Returns
    /// where it was.
    pub async fn hide(&self, local_id: i64) -> Result<Option<ConversationId>, StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            let conversation = messages::hide(&transaction, local_id)?;
            transaction.commit()?;
            Ok(conversation)
        })
        .await
    }

    /// Saves reactions and the cursor that follows them, all or nothing. Returns the conversations
    /// that changed. The messages need not be here yet.
    pub async fn apply_reactions(
        &self,
        batch: Vec<ReactionEvent>,
        cursor: Option<Cursor>,
    ) -> Result<Vec<ConversationId>, StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            let changed = reactions::apply(&transaction, batch)?;
            if let Some(cursor) = cursor {
                cursors::save(&transaction, &cursor)?;
            }
            transaction.commit()?;
            Ok(changed)
        })
        .await
    }

    /// Returns the conversations that changed. Older news than what is known changes nothing.
    pub async fn apply_receipts(
        &self,
        batch: Vec<Receipt>,
    ) -> Result<Vec<ConversationId>, StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            let changed = receipts::apply(&transaction, batch)?;
            transaction.commit()?;
            Ok(changed)
        })
        .await
    }

    /// The latest message that someone else wrote, no later than the one with that local id.
    pub async fn latest_incoming(
        &self,
        conversation: &ConversationId,
        until: Option<i64>,
    ) -> Result<Option<MessageRow>, StoreError> {
        let conversation = conversation.clone();
        self.read(move |db| messages::latest_incoming(db, &conversation, until))
            .await
    }

    /// Offers the originals of messages that could not be shown to `parse`, once for each version
    /// of the `reader`. Whether any of them can be shown now.
    pub async fn reparse(
        &self,
        reader: u32,
        parse: impl Fn(&str) -> Option<Content> + Send + 'static,
    ) -> Result<bool, StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            let changed = content::reparse(&transaction, reader, parse)?;
            transaction.commit()?;
            Ok(changed)
        })
        .await
    }

    /// Whatever was being sent may or may not arrive: nobody is waiting for the answer now.
    /// Only `in_flight` had been handed to the server; the others certainly did not arrive.
    pub async fn interrupt_sends(&self, in_flight: Vec<u64>) -> Result<(), StoreError> {
        self.write(move |db| messages::interrupt_sends(db, &in_flight))
            .await
    }

    /// The stickers that were sent last from this account, the latest first and each once.
    pub async fn recent_stickers(&self, limit: usize) -> Result<Vec<StickerId>, StoreError> {
        self.read(move |db| content::recent_stickers(db, limit))
            .await
    }

    /// The stored original of a message that could not be shown.
    pub async fn raw(&self, local_id: i64) -> Result<Option<String>, StoreError> {
        self.read(move |db| messages::raw(db, local_id)).await
    }

    /// Conversations with at least one message, pinned ones first, then the latest.
    pub async fn conversations(&self) -> Result<Vec<ConversationSummary>, StoreError> {
        self.read(conversations::list).await
    }

    /// Everyone with a name, whether or not there are messages. Sorted the Vietnamese way, by the
    /// last word of the name.
    pub async fn contacts(&self) -> Result<Vec<Contact>, StoreError> {
        self.read(conversations::contacts).await
    }

    /// Names and pictures of people and groups.
    pub async fn upsert_people(&self, people: Vec<Contact>) -> Result<(), StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            conversations::upsert_people(&transaction, &people)?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    /// A text that is to be sent at a certain time.
    pub async fn add_later(
        &self,
        to: &ConversationId,
        due_ms: i64,
        content: Content,
    ) -> Result<(), StoreError> {
        let to = to.clone();
        self.write(move |db| {
            let transaction = db.transaction()?;
            later::add(&transaction, &to, due_ms, &content)?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    /// Of one conversation, the next one first.
    pub async fn later(&self, to: &ConversationId) -> Result<Vec<Later>, StoreError> {
        let to = to.clone();
        self.read(move |db| later::of(db, &to)).await
    }

    /// Of all conversations, those that wait for their time, the next one first.
    pub async fn waiting_later(&self) -> Result<Vec<Later>, StoreError> {
        self.read(later::waiting).await
    }

    /// Makes it a message of its conversation that was not sent, which [`Self::retry`] takes from there. All in one
    /// step, so that it is never nowhere. `None` if somebody else has done so before.
    pub async fn move_later(
        &self,
        id: i64,
        client_id: u64,
        ts_ms: i64,
    ) -> Result<Option<(ConversationId, i64)>, StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            let Some(Later { to, content, .. }) = later::take(&transaction, id)? else {
                return Ok(None);
            };
            let row = messages::insert_outgoing(&transaction, &to, client_id, &content, ts_ms)?;
            messages::set_outgoing_state(&transaction, client_id, MessageState::Failed, None)?;
            transaction.commit()?;
            Ok(Some((to, row)))
        })
        .await
    }

    /// Takes one out to forget it. `None` if somebody else has done so before.
    pub async fn take_later(&self, id: i64) -> Result<Option<Later>, StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            let taken = later::take(&transaction, id)?;
            transaction.commit()?;
            Ok(taken)
        })
        .await
    }

    /// Its time has passed without a chance to send it.
    pub async fn miss_later(&self, id: i64) -> Result<(), StoreError> {
        self.write(move |db| later::miss(db, id)).await
    }

    /// New keys for encrypted conversations, in place of all others. Sessions of before end with it.
    pub async fn begin_secrets(&self, keys: Vec<SecretKey>) -> Result<(), StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            secrets::begin_anew(&transaction, &keys)?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn add_secret_keys(&self, keys: Vec<SecretKey>) -> Result<(), StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            secrets::add_keys(&transaction, &keys)?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn secret_keys(&self) -> Result<Vec<SecretKey>, StoreError> {
        self.read(secrets::keys).await
    }

    pub async fn secret_session(
        &self,
        person: &str,
        device: u32,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, StoreError> {
        let person = person.to_owned();
        self.read(move |db| secrets::session(db, &person, device))
            .await
    }

    /// Everyone that there is an encrypted conversation with.
    pub async fn secret_people(&self) -> Result<Vec<String>, StoreError> {
        self.read(secrets::people).await
    }

    pub async fn secret_devices(&self, person: &str) -> Result<Vec<u32>, StoreError> {
        let person = person.to_owned();
        self.read(move |db| secrets::devices(db, &person)).await
    }

    /// Everything that changes with messages that were opened or sealed. After this they may be shown or sent, and
    /// not before: a key must never be used twice.
    pub async fn step_secrets(&self, steps: Vec<SecretStep>) -> Result<(), StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            for step in &steps {
                secrets::step(&transaction, step)?;
            }
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    /// What was opened before under that name.
    pub async fn secret_opened(
        &self,
        sealed: Vec<u8>,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, StoreError> {
        self.read(move |db| secrets::opened(db, &sealed)).await
    }

    pub async fn forget_secret_session(&self, person: &str, device: u32) -> Result<(), StoreError> {
        let person = person.to_owned();
        self.write(move |db| secrets::forget(db, &person, device))
            .await
    }

    /// Something that this account has to remember, under a name of our own.
    pub async fn keep(&self, name: &'static str, value: &str) -> Result<(), StoreError> {
        let value = value.to_owned();
        self.write(move |db| {
            db.execute(
                "INSERT INTO kept (name, value) VALUES (?1, ?2)
                 ON CONFLICT DO UPDATE SET value = excluded.value",
                [name, &value],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn kept(&self, name: &'static str) -> Result<Option<String>, StoreError> {
        self.read(move |db| {
            let mut query = db.prepare_cached("SELECT value FROM kept WHERE name = ?1")?;
            let found = query.query_row([name], |row| row.get(0));
            Ok(found.optional()?)
        })
        .await
    }

    /// The address of the picture of this account itself.
    pub async fn set_own_avatar(&self, avatar: &str) -> Result<(), StoreError> {
        let avatar = avatar.to_owned();
        self.write(move |db| conversations::set_own_avatar(db, &avatar))
            .await
    }

    /// Empty if it is not known.
    pub async fn own_avatar(&self) -> Result<String, StoreError> {
        self.read(conversations::own_avatar).await
    }

    /// The whole list of friends or of groups. Whoever is missing is no contact any more, but keeps
    /// the name in old conversations.
    pub async fn set_listed(
        &self,
        kind: ConversationKind,
        people: Vec<Contact>,
    ) -> Result<(), StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            conversations::set_listed(&transaction, kind, &people)?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    /// How the conversations are arranged. What is `None` stays as it is.
    pub async fn arrange(&self, news: Arrangement) -> Result<(), StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            if let Some(pinned) = news.pinned {
                conversations::set_pinned(&transaction, &pinned)?;
            }
            if let Some(muted) = news.muted {
                conversations::set_muted(&transaction, &muted)?;
            }
            if let Some(labels) = news.labels {
                conversations::set_labels(&transaction, &labels)?;
            }
            if let Some(marked) = news.marked {
                conversations::set_marked(&transaction, &marked)?;
            }
            if let Some(hidden) = news.hidden {
                conversations::set_hidden(&transaction, &hidden)?;
            }
            if let Some(aside) = news.aside {
                conversations::set_aside(&transaction, &aside)?;
            }
            if let Some(lifetimes) = news.lifetimes {
                conversations::set_lifetimes(&transaction, &lifetimes)?;
            }
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    /// Whether the user has a box for conversations that matter less.
    pub async fn has_two_boxes(&self) -> Result<bool, StoreError> {
        self.read(conversations::has_two_boxes).await
    }

    /// The digits for hidden conversations as the server keeps them, or empty.
    pub async fn hidden_pin(&self) -> Result<String, StoreError> {
        self.read(conversations::hidden_pin).await
    }

    /// When the next message goes away by itself.
    pub async fn next_expiry(&self) -> Result<Option<i64>, StoreError> {
        self.read(messages::next_expiry).await
    }

    /// Removes the messages whose time is over. Returns where they were.
    pub async fn expire(&self, now_ms: i64) -> Result<Vec<ConversationId>, StoreError> {
        self.write(move |db| {
            let transaction = db.transaction()?;
            let changed = messages::expire(&transaction, now_ms)?;
            transaction.commit()?;
            Ok(changed)
        })
        .await
    }

    /// Removes all messages of a conversation from this machine, for good.
    pub async fn clear(&self, conversation: &ConversationId) -> Result<(), StoreError> {
        let conversation = conversation.clone();
        self.write(move |db| {
            let transaction = db.transaction()?;
            messages::clear(&transaction, &conversation)?;
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn labels(&self) -> Result<Vec<Label>, StoreError> {
        self.read(conversations::labels).await
    }

    /// All of it, or up to the message with that local id.
    pub async fn mark_read(
        &self,
        conversation: &ConversationId,
        until: Option<i64>,
    ) -> Result<(), StoreError> {
        let conversation = conversation.clone();
        self.write(move |db| conversations::mark_read(db, &conversation, until))
            .await
    }

    pub async fn cursors(&self) -> Result<Vec<Cursor>, StoreError> {
        self.read(cursors::list).await
    }

    /// Messages with words that begin like those in `query`, without regard to accents, and where
    /// they are. Newest first. `within` looks into one conversation only.
    pub async fn search(
        &self,
        query: &str,
        within: Option<&ConversationId>,
        limit: usize,
    ) -> Result<Vec<(ConversationId, MessageRow)>, StoreError> {
        let Some(query) = fold::match_expression(query) else {
            return Ok(Vec::new());
        };
        let within = within.cloned();
        self.read(move |db| messages::search(db, &query, within.as_ref(), limit))
            .await
    }

    /// Pictures, files or links of a conversation, the newest first.
    pub async fn shared(
        &self,
        conversation: &ConversationId,
        what: Shared,
        limit: usize,
    ) -> Result<Vec<MessageRow>, StoreError> {
        let conversation = conversation.clone();
        self.read(move |db| messages::shared(db, &conversation, what, limit))
            .await
    }

    /// A message with about as many before it as after it, `limit` in all. Oldest first. Empty if it
    /// is not there.
    pub async fn window_around(
        &self,
        conversation: &ConversationId,
        local_id: i64,
        limit: usize,
    ) -> Result<Vec<MessageRow>, StoreError> {
        let conversation = conversation.clone();
        self.read(move |db| messages::window_around(db, &conversation, local_id, limit))
            .await
    }

    /// Finishes what was started, then closes the database for every clone.
    pub async fn close(self) -> Result<(), StoreError> {
        let workers = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(workers) = workers {
            workers.finish().await;
        }
        Ok(())
    }

    async fn write<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Connection) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StoreError> {
        self.workers()?.write(job).await
    }

    async fn read<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Connection) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StoreError> {
        self.workers()?.read(|db| job(db)).await
    }

    fn workers(&self) -> Result<Arc<Workers>, StoreError> {
        let workers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        workers.clone().ok_or(StoreError::Closed)
    }
}
