//! Deterministic sample data, generated on demand so that size costs no memory.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use im_model::{
    AccountId, Contact, ConversationId, ConversationKind, ConversationSummary, ErrorCode,
    MessageKind, MessageRow, MessageState, Reached,
};

use crate::{Change, ChangeSet, PAGE_SIZE, Paging, WINDOW_MAX};

const NOW_MS: i64 = 1_766_700_000_000;
const MINUTE_MS: i64 = 60_000;

const NAMES: [&str; 16] = [
    "Trần Thị Mỹ Duyên",
    "Nguyễn Đức 👨‍👩‍👧",
    "Lê Hoàng Phượng",
    "Phạm Quỳnh Như",
    "Đỗ Ngọc Ánh",
    "Võ Tường Vy",
    "Bùi Khắc Huy",
    "Hoàng Minh Châu",
    "Lớp yoga sáng",
    "Phan Gia Bảo",
    "Dự án vườn rau",
    "Đặng Thu Hà",
    "Vũ Quốc Anh",
    "", // Deleted accounts really come without a name.
    "Cô Lan tầng 3",
    "Trương Hải Yến",
];

const PHRASES: [&str; 8] = [
    "Chiều nay mấy giờ họp vậy?",
    "Ok",
    "Để mình kiểm tra lại rồi báo bạn sau nhé 👍",
    "Đường Nguyễn Huệ đang kẹt xe, chắc trễ khoảng mười lăm phút.",
    "Bản mới chạy mượt hơn hẳn.\nMình đã thử trên cả hai máy.",
    "😂😂😂",
    "Gửi giúp mình địa chỉ với, mình đặt xe qua luôn cho tiện chứ chờ lâu quá rồi, trời lại sắp mưa nữa.",
    "Cảm ơn nhiều!",
];

/// The demo data behind the same operations as a real account.
pub(crate) struct DemoSource {
    demo: Demo,
    summaries: Arc<Vec<ConversationSummary>>,
    windows: Mutex<HashMap<ConversationId, Window>>,
}

struct Window {
    range: Range<usize>,
    rows: Arc<Vec<MessageRow>>,
}

impl DemoSource {
    pub(crate) fn new(conversations: usize, messages: usize) -> Self {
        let demo = Demo::new(conversations, messages);
        Self {
            summaries: Arc::new(demo.summaries()),
            demo,
            windows: Mutex::default(),
        }
    }

    pub(crate) fn account(&self) -> AccountId {
        self.demo.account()
    }

    pub(crate) fn conversations(&self, account: &AccountId) -> Arc<Vec<ConversationSummary>> {
        if *account == self.demo.account() {
            self.summaries.clone()
        } else {
            Arc::default()
        }
    }

    pub(crate) fn contacts(&self, account: &AccountId) -> Arc<Vec<Contact>> {
        let summaries = self.conversations(account);
        let named = summaries.iter().filter(|summary| !summary.title.is_empty());
        let contacts = named.map(|summary| Contact {
            id: summary.id.clone(),
            name: summary.title.clone(),
            avatar: summary.avatar.clone(),
        });
        Arc::new(contacts.collect())
    }

    pub(crate) fn message_window(
        &self,
        account: &AccountId,
        id: &ConversationId,
    ) -> Arc<Vec<MessageRow>> {
        if *account != self.demo.account() {
            return Arc::default();
        }
        self.windows()
            .get(id)
            .map(|w| w.rows.clone())
            .unwrap_or_default()
    }

    pub(crate) fn page(
        &self,
        changes: &ChangeSet,
        account: &AccountId,
        id: &ConversationId,
        paging: Paging,
    ) -> Result<(), ErrorCode> {
        let index = self.demo.position(account, id).ok_or(ErrorCode::NotFound)?;
        let last = self.demo.message_count();
        let mut windows = self.windows();
        let open = windows.get(id).map(|w| w.range.clone());
        let range = match (paging, open.clone()) {
            (Paging::Newest, _) => last.saturating_sub(PAGE_SIZE)..last,
            (_, None) | (Paging::Around(_), _) => return Err(ErrorCode::NotFound),
            (Paging::Older, Some(Range { start, end })) => {
                let start = start.saturating_sub(PAGE_SIZE);
                start..end.min(start + WINDOW_MAX)
            }
            (Paging::Newer, Some(Range { start, end })) => {
                let end = (end + PAGE_SIZE).min(last);
                start.max(end.saturating_sub(WINDOW_MAX))..end
            }
        };
        // Whoever opens a conversation has no rows yet, so that is always announced.
        if paging == Paging::Newest || open != Some(range.clone()) {
            let rows = Arc::new(self.demo.rows(index, range.clone()));
            windows.insert(id.clone(), Window { range, rows });
            drop(windows);
            changes.mark(Change::Messages(*account, id.clone()));
        }
        Ok(())
    }

    fn windows(&self) -> MutexGuard<'_, HashMap<ConversationId, Window>> {
        self.windows.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Demo {
    account: AccountId,
    conversations: usize,
    messages: usize,
}

impl Demo {
    fn new(conversations: usize, messages: usize) -> Self {
        Self {
            account: AccountId::from_bytes(*b"semlz demo data."),
            conversations,
            messages,
        }
    }

    fn account(&self) -> AccountId {
        self.account
    }

    fn message_count(&self) -> usize {
        self.messages
    }

    fn position(&self, account: &AccountId, id: &ConversationId) -> Option<usize> {
        let index = id
            .remote_id
            .parse()
            .ok()
            .filter(|i| *i < self.conversations)?;
        (*account == self.account && conversation_id(index) == *id).then_some(index)
    }

    fn summaries(&self) -> Vec<ConversationSummary> {
        (0..self.conversations)
            .map(|index| {
                let latest = self.messages.checked_sub(1).map(|n| self.row(index, n));
                let (outgoing, sender) = latest
                    .as_ref()
                    .map_or((false, ""), |row| (row.outgoing, &*row.sender_name));
                ConversationSummary {
                    id: conversation_id(index),
                    title: title(index),
                    avatar: String::new(),
                    preview_outgoing: outgoing,
                    preview_sender: sender.into(),
                    preview_recalled: false,
                    preview_kind: MessageKind::Text,
                    preview: latest.map(|row| row.body).unwrap_or_default(),
                    last_ts_ms: last_ts_ms(index),
                    unread: if mix(index, 0).is_multiple_of(5) {
                        (mix(index, 1) % 120) as u32
                    } else {
                        0
                    },
                    marked: false,
                    pinned: false,
                    muted_until_ms: 0,
                    label: None,
                    hidden: false,
                    aside: false,
                    lifetime_ms: 0,
                }
            })
            .collect()
    }

    fn rows(&self, index: usize, range: Range<usize>) -> Vec<MessageRow> {
        range.map(|n| self.row(index, n)).collect()
    }

    fn row(&self, index: usize, n: usize) -> MessageRow {
        let outgoing = mix(index, n).is_multiple_of(3);
        let sender = match conversation_id(index).kind {
            _ if outgoing => 0,
            ConversationKind::Direct => index,
            ConversationKind::Group => index + 1 + (mix(n, index) % 5) as usize,
        };
        MessageRow {
            local_id: n as i64,
            server_id: Some(format!("{index}-{n}")),
            client_id: None,
            sender_id: sender.to_string(),
            sender_name: if outgoing {
                String::new()
            } else {
                name(sender).into()
            },
            sender_avatar: String::new(),
            body: phrase(index, n).into(),
            kind: MessageKind::Text,
            attachment: None,
            quote: None,
            reactions: Vec::new(),
            ts_ms: last_ts_ms(index) - (self.messages - 1 - n) as i64 * MINUTE_MS,
            outgoing,
            state: MessageState::Sent,
            recalled: false,
            removed: false,
            reached: Reached::Server,
            expires_ms: 0,
            seen_by: vec![],
            mentions: Vec::new(),
            styles: Vec::new(),
        }
    }
}

fn conversation_id(index: usize) -> ConversationId {
    ConversationId {
        kind: if index % 4 == 3 {
            ConversationKind::Group
        } else {
            ConversationKind::Direct
        },
        remote_id: index.to_string(),
    }
}

fn title(index: usize) -> String {
    match conversation_id(index).kind {
        ConversationKind::Group => format!("Nhóm {} · {}", index / 4 + 1, name(index)),
        ConversationKind::Direct => name(index).into(),
    }
}

fn last_ts_ms(index: usize) -> i64 {
    NOW_MS - index as i64 * 17 * MINUTE_MS
}

fn name(index: usize) -> &'static str {
    NAMES[index % NAMES.len()]
}

fn phrase(index: usize, n: usize) -> &'static str {
    PHRASES[(mix(n, index) >> 8) as usize % PHRASES.len()]
}

/// Scrambles two indices into a repeatable pseudo-random number.
fn mix(a: usize, b: usize) -> u64 {
    let mut x = (a as u64) << 32 ^ b as u64;
    x = (x ^ x >> 31).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ x >> 29).wrapping_mul(0xd6e8_feb8_6659_fd93);
    x ^ x >> 32
}
