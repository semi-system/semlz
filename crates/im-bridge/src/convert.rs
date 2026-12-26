use im_engine::Change;
use im_model::{
    ConversationId, ConversationKind, ConversationSummary, MessageKind, MessageRow, MessageState,
};

use crate::ffi;

/// `d:<id>` for a person, `g:<id>` for a group.
pub(crate) fn key(id: &ConversationId) -> String {
    let prefix = match id.kind {
        ConversationKind::Direct => "d:",
        ConversationKind::Group => "g:",
    };
    format!("{prefix}{}", id.remote_id)
}

pub(crate) fn parse_key(key: &str) -> Option<ConversationId> {
    let (kind, remote_id) = if let Some(id) = key.strip_prefix("d:") {
        (ConversationKind::Direct, id)
    } else {
        (ConversationKind::Group, key.strip_prefix("g:")?)
    };
    Some(ConversationId {
        kind,
        remote_id: remote_id.into(),
    })
}

pub(crate) fn conversation_item(summary: &ConversationSummary) -> ffi::ConversationItem {
    ffi::ConversationItem {
        key: key(&summary.id),
        title: summary.title.clone(),
        preview: summary.preview.clone(),
        last_ts_ms: summary.last_ts_ms,
        unread: summary.unread,
    }
}

pub(crate) fn message_item(row: &MessageRow) -> ffi::MessageItem {
    ffi::MessageItem {
        local_id: row.local_id,
        sender_name: row.sender_name.clone(),
        body: row.body.clone(),
        ts_ms: row.ts_ms,
        outgoing: row.outgoing,
        supported: row.kind == MessageKind::Text,
        state: match row.state {
            MessageState::Sending => ffi::MessageState::Sending,
            MessageState::Sent => ffi::MessageState::Sent,
            MessageState::Failed => ffi::MessageState::Failed,
            MessageState::Uncertain => ffi::MessageState::Uncertain,
        },
    }
}

pub(crate) fn change_item(change: Change) -> ffi::ChangeItem {
    let mut item = ffi::ChangeItem {
        kind: ffi::ChangeKind::Accounts,
        account: String::new(),
        conversation: String::new(),
        request: 0,
        error: 0,
    };
    match change {
        // The interface learns about logins from milestone 1, task 9 on.
        Change::Accounts | Change::Login(_) => {}
        Change::Conversations(account) => {
            item.kind = ffi::ChangeKind::Conversations;
            item.account = account.to_string();
        }
        Change::Messages(account, conversation) => {
            item.kind = ffi::ChangeKind::Messages;
            item.account = account.to_string();
            item.conversation = key(&conversation);
        }
        Change::CommandDone { request, result } => {
            item.kind = ffi::ChangeKind::CommandDone;
            item.request = request;
            item.error = result.err().map_or(0, |code| code as u8);
        }
    }
    item
}
