#![allow(dead_code)] // Not every test file uses every helper.

use im_model::{ConversationId, ConversationKind, MessageKind};
use im_store::{DbKey, IncomingMessage, Store};
use tempfile::TempDir;

pub struct Fixture {
    pub store: Store,
    pub folder: TempDir,
    pub key: DbKey,
}

pub fn fixture() -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let key = DbKey::random();
    let store = Store::open(&folder.path().join("store.db"), &key).unwrap();
    Fixture { store, folder, key }
}

pub fn direct(id: &str) -> ConversationId {
    ConversationId {
        kind: ConversationKind::Direct,
        remote_id: id.into(),
    }
}

pub fn group(id: &str) -> ConversationId {
    ConversationId {
        kind: ConversationKind::Group,
        remote_id: id.into(),
    }
}

/// An incoming text that arrived live.
pub fn message(
    conversation: &ConversationId,
    server_id: &str,
    ts_ms: i64,
    body: &str,
) -> IncomingMessage {
    IncomingMessage {
        conversation: conversation.clone(),
        server_id: server_id.into(),
        client_id: None,
        sender_id: "1000002".into(),
        sender_name: "Đỗ Ngọc Ánh".into(),
        body: body.into(),
        kind: MessageKind::Text,
        attachment: None,
        quote: None,
        mentions: vec![],
        styles: vec![],
        ts_ms,
        outgoing: false,
        raw: None,
        live: true,
        recalls: None,
        lifetime_ms: 0,
    }
}

/// Our own message as the server repeats it to us.
pub fn echo(
    conversation: &ConversationId,
    server_id: &str,
    client_id: u64,
    body: &str,
) -> IncomingMessage {
    IncomingMessage {
        client_id: Some(client_id),
        sender_id: "1000001".into(),
        outgoing: true,
        ..message(conversation, server_id, 500, body)
    }
}

pub fn text(body: &str) -> im_model::Content {
    im_model::Content {
        body: body.into(),
        ..Default::default()
    }
}

pub fn person(id: ConversationId, name: &str) -> im_model::Contact {
    im_model::Contact {
        avatar: format!("https://a.zdn.vn/{}", id.remote_id),
        id,
        name: name.into(),
    }
}
