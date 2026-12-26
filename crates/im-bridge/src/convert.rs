use im_engine::{AccountInfo, AccountStatus, Change, LoginState};
use im_model::{
    Contact, ConversationId, ConversationKind, ConversationSummary, MessageKind, MessageRow,
    MessageState,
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
        preview_outgoing: summary.preview_outgoing,
        preview_sender: summary.preview_sender.clone(),
        preview_recalled: summary.preview_recalled,
        last_ts_ms: summary.last_ts_ms,
        unread: summary.unread,
    }
}

pub(crate) fn contact_item(contact: &Contact) -> ffi::ContactItem {
    ffi::ContactItem {
        key: key(&contact.id),
        name: contact.name.clone(),
    }
}

pub(crate) fn account_item(info: AccountInfo) -> ffi::AccountItem {
    ffi::AccountItem {
        id: info.id.to_string(),
        name: info.display_name,
        status: match info.status {
            AccountStatus::Connecting => ffi::AccountStatus::Connecting,
            AccountStatus::Online => ffi::AccountStatus::Online,
            AccountStatus::Offline => ffi::AccountStatus::Offline,
            AccountStatus::Expired => ffi::AccountStatus::Expired,
            AccountStatus::Unavailable => ffi::AccountStatus::Unavailable,
        },
        unread: info.unread,
        complete: info.complete,
    }
}

pub(crate) fn login_item(state: Option<LoginState>) -> ffi::LoginItem {
    let mut item = ffi::LoginItem {
        step: ffi::LoginStep::Gone,
        png: Vec::new(),
        expires_at_ms: 0,
        name: String::new(),
        retry_after_s: 0,
        code: 0,
        account: String::new(),
        again: false,
    };
    item.step = match state {
        None => ffi::LoginStep::Gone,
        Some(LoginState::Requesting) => ffi::LoginStep::Requesting,
        Some(LoginState::WaitingScan {
            png,
            expires_at_ms,
            again,
        }) => {
            item.png = png;
            item.again = again;
            item.expires_at_ms = expires_at_ms;
            ffi::LoginStep::WaitingScan
        }
        Some(LoginState::WaitingConfirm { name }) => {
            item.name = name;
            ffi::LoginStep::WaitingConfirm
        }
        Some(LoginState::Authorized) => ffi::LoginStep::Authorized,
        Some(LoginState::Expired) => ffi::LoginStep::Expired,
        Some(LoginState::Limited { retry_after_s }) => {
            item.retry_after_s = retry_after_s;
            ffi::LoginStep::Limited
        }
        Some(LoginState::Refused { code }) => {
            item.code = code;
            ffi::LoginStep::Refused
        }
        Some(LoginState::Failed(error)) => {
            item.code = error as i64;
            ffi::LoginStep::Failed
        }
    };
    item
}

pub(crate) fn message_item(row: &MessageRow) -> ffi::MessageItem {
    ffi::MessageItem {
        local_id: row.local_id,
        sender_id: row.sender_id.clone(),
        sender_name: row.sender_name.clone(),
        body: row.body.clone(),
        ts_ms: row.ts_ms,
        outgoing: row.outgoing,
        supported: row.kind == MessageKind::Text,
        recalled: row.recalled,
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
        Change::Accounts => {}
        Change::Login(login) => {
            item.kind = ffi::ChangeKind::Login;
            item.request = login;
        }
        Change::Conversations(account) => {
            item.kind = ffi::ChangeKind::Conversations;
            item.account = account.to_string();
        }
        Change::Contacts(account) => {
            item.kind = ffi::ChangeKind::Contacts;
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
