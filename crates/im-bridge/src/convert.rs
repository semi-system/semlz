use im_engine::{
    AccountInfo, AccountStatus, CallEnd, CallState, CallStep, Change, FilmPicture, LoginState,
    NotShown, Showing,
};
use im_model::{
    Attachment, BoardItem, Contact, ConversationId, ConversationKind, ConversationSummary, Gender,
    GroupInfo, GroupSetting, Label, Member, MessageKind, MessageRow, MessageState, Note, Person,
    Poll, Quote, Reached, Role,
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
        avatar: summary.avatar.clone(),
        preview: summary.preview.clone(),
        preview_outgoing: summary.preview_outgoing,
        preview_sender: summary.preview_sender.clone(),
        preview_recalled: summary.preview_recalled,
        preview_kind: kind_item(summary.preview_kind),
        last_ts_ms: summary.last_ts_ms,
        unread: summary.unread,
        marked: summary.marked,
        aside: summary.aside,
        pinned: summary.pinned,
        muted_until_ms: summary.muted_until_ms,
        label: summary.label.unwrap_or(0),
        hidden: summary.hidden,
        lifetime_ms: summary.lifetime_ms,
    }
}

pub(crate) fn label_item(label: &Label) -> ffi::LabelItem {
    ffi::LabelItem {
        id: label.id,
        name: label.name.clone(),
        color: label.color.clone(),
    }
}

fn role_item(role: Role) -> ffi::GroupRole {
    match role {
        Role::Owner => ffi::GroupRole::Owner,
        Role::Deputy => ffi::GroupRole::Deputy,
        Role::Member => ffi::GroupRole::Member,
    }
}

fn member_items(members: &[Member]) -> Vec<ffi::MemberItem> {
    let items = members.iter().map(|member| ffi::MemberItem {
        id: member.id.clone(),
        name: member.name.clone(),
        avatar: member.avatar.clone(),
        role: role_item(member.role),
    });
    items.collect()
}

pub(crate) fn group_item(group: &GroupInfo) -> ffi::GroupItem {
    ffi::GroupItem {
        id: group.id.clone(),
        name: group.name.clone(),
        avatar: group.avatar.clone(),
        about: group.about.clone(),
        members: member_items(&group.members),
        total: group.total,
        role: role_item(group.role),
        settings: GroupSetting::ALL
            .iter()
            .map(|setting| group.has(*setting))
            .collect(),
        link: group.link.clone(),
        waiting: member_items(&group.waiting),
        blocked: member_items(&group.blocked),
    }
}

pub(crate) fn poll_item(poll: Poll) -> ffi::PollItem {
    let options = poll.options.into_iter().map(|option| ffi::PollOptionItem {
        id: option.id,
        text: option.text,
        votes: option.votes,
        ours: option.ours,
        voters: option.voters,
    });
    ffi::PollItem {
        id: poll.id,
        question: poll.question,
        options: options.collect(),
        voters: poll.voters,
        rules: ffi::PollRulesItem {
            several: poll.rules.several,
            extendable: poll.rules.extendable,
            anonymous: poll.rules.anonymous,
            hidden: poll.rules.hidden,
            closes_ms: poll.rules.closes_ms,
        },
        closed: poll.closed,
        ours: poll.ours,
        created_ms: poll.created_ms,
    }
}

pub(crate) fn board_entry(item: BoardItem) -> ffi::BoardEntry {
    let (poll, note) = match item {
        BoardItem::Poll(poll) => (poll, Note::default()),
        BoardItem::Note(note) => (Poll::default(), note),
    };
    ffi::BoardEntry {
        poll: poll_item(poll),
        note: note.id,
        text: note.text,
        creator: note.creator,
        ours: note.ours,
        created_ms: note.created_ms,
    }
}

pub(crate) fn person_item(person: &Person, words: &str, received: bool) -> ffi::PersonItem {
    ffi::PersonItem {
        id: person.id.clone(),
        name: person.name.clone(),
        own_name: person.own_name.clone(),
        avatar: person.avatar.clone(),
        large_avatar: person.large_avatar.clone(),
        about: person.about.clone(),
        birthday: person.birthday.clone(),
        gender: match person.gender {
            Gender::Unknown => ffi::Gender::Unknown,
            Gender::Male => ffi::Gender::Male,
            Gender::Female => ffi::Gender::Female,
        },
        cover: person.cover.clone(),
        phone: person.phone.clone(),
        groups: person.groups.clone(),
        is_friend: person.is_friend,
        is_blocked: person.is_blocked,
        is_official: person.is_official,
        words: words.into(),
        received,
        suggestion: String::new(),
    }
}

pub(crate) fn contact_item(contact: &Contact) -> ffi::ContactItem {
    ffi::ContactItem {
        key: key(&contact.id),
        name: contact.name.clone(),
        avatar: contact.avatar.clone(),
    }
}

pub(crate) fn account_item(info: AccountInfo) -> ffi::AccountItem {
    ffi::AccountItem {
        id: info.id.to_string(),
        person: info.person,
        name: info.display_name,
        avatar: info.avatar,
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
        Some(LoginState::WaitingConfirm { name, picture }) => {
            item.name = name;
            item.png = picture;
            ffi::LoginStep::WaitingConfirm
        }
        Some(LoginState::Letters {
            picture,
            expires_at_ms,
            again,
        }) => {
            item.png = picture;
            item.again = again;
            item.expires_at_ms = expires_at_ms;
            ffi::LoginStep::Letters
        }
        Some(LoginState::Code { refused }) => {
            item.code = refused;
            ffi::LoginStep::Code
        }
        Some(LoginState::NewPassword { refused }) => {
            item.code = refused;
            ffi::LoginStep::NewPassword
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
        sender_avatar: row.sender_avatar.clone(),
        body: row.body.clone(),
        ts_ms: row.ts_ms,
        outgoing: row.outgoing,
        kind: kind_item(row.kind),
        on_server: row.is_at_server(),
        answerable: row.is_at_server() && row.client_id.is_some(),
        seen_by: row.seen_by.clone(),
        reached: match row.reached {
            Reached::Server => ffi::Reached::Server,
            Reached::Device => ffi::Reached::Device,
            Reached::Eyes => ffi::Reached::Eyes,
        },
        mentions: row
            .mentions
            .iter()
            .map(|mention| ffi::MentionItem {
                user_id: mention.user_id.clone(),
                start: mention.start,
                length: mention.length,
            })
            .collect(),
        styles: row
            .styles
            .iter()
            .map(|style| ffi::StyleItem {
                start: style.start,
                length: style.length,
                look: style.look.clone(),
            })
            .collect(),
        attachment: row
            .attachment
            .as_ref()
            .map(attachment_item)
            .unwrap_or_default(),
        quote: quote_item(row.quote.as_ref()),
        reactions: row
            .reactions
            .iter()
            .map(|reaction| ffi::ReactionItem {
                icon: reaction.icon.clone(),
                count: reaction.count,
                mine: reaction.mine,
            })
            .collect(),
        recalled: row.recalled,
        removed: row.removed,
        passing: row.expires_ms > 0,
        state: match row.state {
            MessageState::Sending => ffi::MessageState::Sending,
            MessageState::Sent => ffi::MessageState::Sent,
            MessageState::Failed => ffi::MessageState::Failed,
            MessageState::Uncertain => ffi::MessageState::Uncertain,
        },
    }
}

pub(crate) fn hit_item((conversation, row): (ConversationId, MessageRow)) -> ffi::HitItem {
    ffi::HitItem {
        conversation: key(&conversation),
        local_id: row.local_id,
        sender_name: row.sender_name,
        outgoing: row.outgoing,
        kind: kind_item(row.kind),
        body: row.body,
        ts_ms: row.ts_ms,
    }
}

fn kind_item(kind: MessageKind) -> ffi::MessageKind {
    match kind {
        MessageKind::Text => ffi::MessageKind::Text,
        MessageKind::Unsupported => ffi::MessageKind::Unsupported,
        MessageKind::Photo => ffi::MessageKind::Photo,
        MessageKind::Sticker => ffi::MessageKind::Sticker,
        MessageKind::File => ffi::MessageKind::File,
        MessageKind::Voice => ffi::MessageKind::Voice,
        MessageKind::Video => ffi::MessageKind::Video,
        MessageKind::Gif => ffi::MessageKind::Gif,
        MessageKind::Link => ffi::MessageKind::Link,
        MessageKind::Notice => ffi::MessageKind::Notice,
        MessageKind::Contact => ffi::MessageKind::Contact,
        MessageKind::Location => ffi::MessageKind::Location,
        MessageKind::Reminder => ffi::MessageKind::Reminder,
        MessageKind::BankCard => ffi::MessageKind::BankCard,
        MessageKind::Drawn => ffi::MessageKind::Drawn,
        MessageKind::Poll => ffi::MessageKind::Poll,
        MessageKind::Call => ffi::MessageKind::Call,
    }
}

fn attachment_item(attachment: &Attachment) -> ffi::AttachmentItem {
    ffi::AttachmentItem {
        url: attachment.url.clone(),
        thumb: attachment.thumb.clone(),
        name: attachment.name.clone(),
        size: attachment.size,
        width: attachment.width,
        height: attachment.height,
        duration_ms: attachment.duration_ms,
        album: attachment.album.clone(),
        album_place: attachment.album_place,
    }
}

pub(crate) fn quote_item(quote: Option<&Quote>) -> ffi::QuoteItem {
    let quote = quote.cloned().unwrap_or_default();
    ffi::QuoteItem {
        server_id: quote.server_id,
        client_id: quote.client_id,
        kind: kind_item(quote.kind),
        sender_name: quote.sender_name,
        text: quote.text,
    }
}

/// Empty if there is none.
pub(crate) fn picture_item(picture: Option<FilmPicture>) -> ffi::PictureItem {
    let (width, height, pixels) =
        picture.map_or_else(Default::default, |p| (p.width, p.height, p.pixels));
    ffi::PictureItem {
        width,
        height,
        pixels,
    }
}

pub(crate) fn call_item(call: Option<CallState>) -> ffi::CallItem {
    let Some(call) = call else {
        return ffi::CallItem {
            number: 0,
            account: String::new(),
            person: String::new(),
            in_group: false,
            group: String::new(),
            others: Vec::new(),
            could_not_add: false,
            incoming: false,
            video: false,
            width: 0,
            height: 0,
            showing: ffi::CallShowing::Off,
            shows_screen: false,
            own_width: 0,
            own_height: 0,
            tape_s: -1,
            tape_file: String::new(),
            tape_failed: false,
            step: ffi::CallStep::None,
            talked_ms: 0,
            muted: false,
            held: false,
            deaf: false,
            silent_there: false,
            weak: false,
            level: 0,
        };
    };
    let (width, height) = call.sight.unwrap_or_default();
    let (own_width, own_height) = call.own_sight.unwrap_or_default();
    let seconds = call.taping.seconds.map(i64::try_from);
    let file = call.taping.file;
    ffi::CallItem {
        number: call.number,
        account: call.account.to_string(),
        person: call.person,
        in_group: call.room.is_some(),
        group: call
            .room
            .as_ref()
            .map_or_else(String::new, |room| room.group.clone()),
        could_not_add: call.room.as_ref().is_some_and(|room| room.could_not_add),
        others: call
            .room
            .into_iter()
            .flat_map(|room| room.others)
            .map(|partner| {
                let (width, height) = partner.sight.unwrap_or_default();
                ffi::CallPartnerItem {
                    id: partner.id,
                    person: partner.person,
                    silent: partner.is_silent,
                    width,
                    height,
                }
            })
            .collect(),
        incoming: call.incoming,
        video: call.is_video,
        width,
        height,
        showing: match call.showing {
            Showing::Off => ffi::CallShowing::Off,
            Showing::Preparing => ffi::CallShowing::Preparing,
            Showing::On => ffi::CallShowing::On,
            Showing::Failed(NotShown::NoCamera) => ffi::CallShowing::NoCamera,
            Showing::Failed(NotShown::NoCoder) => ffi::CallShowing::NoCoder,
            Showing::Failed(NotShown::NoScreen) => ffi::CallShowing::NoScreen,
        },
        shows_screen: call.shows_screen,
        own_width,
        own_height,
        tape_s: seconds.and_then(Result::ok).unwrap_or(-1),
        tape_file: file.map_or_else(String::new, |file| file.to_string_lossy().into_owned()),
        tape_failed: call.taping.failed,
        step: match call.step {
            CallStep::Calling => ffi::CallStep::Calling,
            CallStep::Ringing => ffi::CallStep::Ringing,
            CallStep::Connecting => ffi::CallStep::Connecting,
            CallStep::Talking => ffi::CallStep::Talking,
            CallStep::Over(end) => match end {
                CallEnd::HungUp => ffi::CallStep::HungUp,
                CallEnd::GivenUp => ffi::CallStep::GivenUp,
                CallEnd::Declined => ffi::CallStep::Declined,
                CallEnd::NoAnswer => ffi::CallStep::NoAnswer,
                CallEnd::Elsewhere => ffi::CallStep::Elsewhere,
                CallEnd::Refused => ffi::CallStep::Refused,
                CallEnd::Lost => ffi::CallStep::Lost,
                CallEnd::NoDevice => ffi::CallStep::NoDevice,
            },
        },
        talked_ms: i64::try_from(call.talked.as_millis()).unwrap_or(i64::MAX),
        muted: call.muted,
        held: call.held,
        deaf: call.deaf,
        silent_there: call.silent_there,
        weak: call.weak,
        level: call.level,
    }
}

pub(crate) fn change_item(change: Change) -> ffi::ChangeItem {
    let mut item = ffi::ChangeItem {
        kind: ffi::ChangeKind::Accounts,
        account: String::new(),
        conversation: String::new(),
        person: String::new(),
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
        Change::Typing(account, conversation, person) => {
            item.kind = ffi::ChangeKind::Typing;
            item.account = account.to_string();
            item.person = person;
            item.conversation = key(&conversation);
        }
        Change::Reminders(account) => {
            item.kind = ffi::ChangeKind::Reminders;
            item.account = account.to_string();
        }
        Change::Later(account) => {
            item.kind = ffi::ChangeKind::Later;
            item.account = account.to_string();
        }
        Change::Progress(request) => {
            item.kind = ffi::ChangeKind::Progress;
            item.request = request;
        }
        Change::Sending(account) => {
            item.kind = ffi::ChangeKind::Sending;
            item.account = account.to_string();
        }
        Change::Call => item.kind = ffi::ChangeKind::Call,
        Change::CommandDone { request, result } => {
            item.kind = ffi::ChangeKind::CommandDone;
            item.request = request;
            item.error = result.err().map_or(0, |code| code as u8);
        }
    }
    item
}
