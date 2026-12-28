//! The history in one file that opens with a password.

mod common;

use std::path::PathBuf;

use common::{Fixture, direct, echo, fixture, group, message, text};
use im_model::{Contact, Mention, MessageState, Quote, Style};
use im_store::{Backup, IncomingMessage, Progress, ReactionEvent, Recalled, Receipt, StoreError};

const ME: &str = "1000001";
const PASSWORD: &str = "một câu dài ' \" --";

impl Fixture {
    fn file(&self) -> PathBuf {
        self.folder.path().join("bản lưu.semlz")
    }
    fn scratch(&self) -> PathBuf {
        self.folder.path().join("scratch")
    }
}

async fn write(from: &Fixture) -> u64 {
    let go = |_, _| true;
    let written = from.store.back_up(&from.file(), PASSWORD, ME, go).await;
    written.unwrap()
}

/// The way the application takes one in.
async fn take_in(from: &Fixture, to: &Fixture) -> usize {
    let mut backup = Backup::open(&from.file(), &to.scratch(), PASSWORD, ME).unwrap();
    let mut count = 0;
    loop {
        let next = backup.next(2).unwrap();
        if next.is_empty() {
            break;
        }
        count += next.len();
        to.store.apply(next, None).await.unwrap();
    }
    let people = backup.people().unwrap();
    to.store.name_unknown(people).await.unwrap();
    let reactions = backup.reactions().unwrap();
    to.store.apply_reactions(reactions, None).await.unwrap();
    let receipts = backup.receipts().unwrap();
    to.store.apply_receipts(receipts).await.unwrap();
    count
}

#[tokio::test]
async fn everything_said_is_there_again() {
    let (old, new) = (fixture(), fixture());
    let (anh, team) = (direct("1000002"), group("2000001"));
    let rich = IncomingMessage {
        quote: Some(Quote {
            server_id: "1".into(),
            client_id: "11".into(),
            sender_id: ME.into(),
            sender_name: "Tôi".into(),
            text: "câu cũ".into(),
            ..Quote::default()
        }),
        mentions: vec![Mention {
            start: 0,
            length: 4,
            user_id: "1000003".into(),
        }],
        styles: vec![Style {
            start: 5,
            length: 3,
            look: "b".into(),
        }],
        ..message(&team, "2", 200, "@Tâm nhé")
    };
    let taken_back = message(&anh, "3", 300, "lỡ lời");
    let recall = IncomingMessage {
        recalls: Some(Recalled {
            server_id: Some("3".into()),
            client_id: None,
        }),
        ..message(&anh, "4", 310, "")
    };
    let batch = vec![echo(&anh, "1", 11, "chào"), rich, taken_back, recall];
    old.store.apply(batch, None).await.unwrap();
    let person = |id: &str, name: &str| Contact {
        id: direct(id),
        name: name.into(),
        avatar: "https://example.com/a.jpg".into(),
    };
    old.store
        .upsert_people(vec![
            person("1000002", "Ánh"),
            person("1000009", "Người lạ"),
        ])
        .await
        .unwrap();
    let heart = ReactionEvent {
        conversation: team.clone(),
        server_id: "2".into(),
        user_id: "1000003".into(),
        icon: "/-heart".into(),
        mine: false,
        ts_ms: Some(210),
    };
    old.store.apply_reactions(vec![heart], None).await.unwrap();
    let seen = Receipt {
        conversation: anh.clone(),
        progress: Progress::Seen,
        people: vec!["1000002".into()],
        server_id: Some("1".into()),
        ts_ms: None,
    };
    old.store.apply_receipts(vec![seen]).await.unwrap();

    assert_eq!(write(&old).await, 3);
    take_in(&old, &new).await;
    for conversation in [&anh, &team] {
        let of = async |from: &Fixture| {
            let mut rows = from.store.window(conversation, None, 10).await.unwrap();
            rows.iter_mut().for_each(|row| row.local_id = 0);
            rows
        };
        assert_eq!(of(&new).await, of(&old).await);
    }
    let list = new.store.conversations().await.unwrap();
    assert!(list.iter().all(|c| c.unread == 0), "it is not news");
    assert_eq!(list.iter().find(|c| c.id == anh).unwrap().title, "Ánh");
    assert_eq!(
        new.store.search("tam nhe", None, 10).await.unwrap().len(),
        1
    );
    assert!(!new.scratch().exists());
    let friends = new.store.contacts().await.unwrap();
    assert!(
        friends.is_empty(),
        "who is a friend is for the server to say"
    );
}

#[tokio::test]
async fn what_is_here_already_stays_as_it_is() {
    let (old, new) = (fixture(), fixture());
    let anh = direct("1000002");
    let both = vec![
        message(&anh, "1", 100, "một"),
        message(&anh, "2", 200, "hai"),
    ];
    old.store.apply(both.clone(), None).await.unwrap();
    write(&old).await;
    new.store.apply(both, None).await.unwrap();
    let rows = new.store.window(&anh, None, 10).await.unwrap();
    new.store.hide(rows[0].local_id).await.unwrap();
    let named = Contact {
        id: anh.clone(),
        name: "Tên mới".into(),
        avatar: String::new(),
    };
    new.store.upsert_people(vec![named]).await.unwrap();
    take_in(&old, &new).await;
    take_in(&old, &new).await;
    let rows = new.store.window(&anh, None, 10).await.unwrap();
    let removed: Vec<_> = rows.iter().map(|row| row.removed).collect();
    assert_eq!(
        removed,
        [true, false],
        "neither twice nor back after it was removed"
    );
    let list = new.store.conversations().await.unwrap();
    assert_eq!((&*list[0].title, list[0].unread), ("Tên mới", 2));
}

#[tokio::test]
async fn what_should_go_away_or_was_never_sent_is_left_out() {
    let old = fixture();
    let anh = direct("1000002");
    let short = IncomingMessage {
        lifetime_ms: i64::MAX / 2,
        ..message(&anh, "1", 100, "tự xóa")
    };
    old.store.apply(vec![short], None).await.unwrap();
    old.store
        .insert_outgoing(&anh, 5, &text("chưa gửi"), 200)
        .await
        .unwrap();
    old.store
        .set_outgoing_state(5, MessageState::Failed, None)
        .await
        .unwrap();
    assert_eq!(write(&old).await, 0);
}

#[tokio::test]
async fn only_the_password_and_the_account_open_it() {
    let old = fixture();
    let anh = direct("1000002");
    let secret = message(&anh, "1", 100, "chuyện riêng của hai người");
    old.store.apply(vec![secret], None).await.unwrap();
    write(&old).await;
    let bytes = std::fs::read(old.file()).unwrap();
    for word in ["riêng", "SQLite", ME] {
        let word = word.as_bytes();
        assert!(!bytes.windows(word.len()).any(|part| part == word));
    }
    let open = |password: &str, account: &str| {
        let opened = Backup::open(&old.file(), &old.scratch(), password, account);
        assert!(opened.is_ok() || !old.scratch().exists());
        opened.map(|backup| backup.len())
    };
    assert_eq!(open(PASSWORD, ME), Ok(1));
    assert_eq!(open("sai", ME), Err(StoreError::WrongKey));
    assert_eq!(open("", ME), Err(StoreError::WrongKey));
    assert_eq!(open(PASSWORD, "1000009"), Err(StoreError::OtherAccount));
    std::fs::write(old.file(), "một tệp nào đó").unwrap();
    assert_eq!(open(PASSWORD, ME), Err(StoreError::WrongKey));
    std::fs::write(old.file(), &bytes[..bytes.len() / 2]).unwrap();
    assert!(open(PASSWORD, ME).is_err());
    std::fs::remove_file(old.file()).unwrap();
    assert_eq!(open(PASSWORD, ME), Err(StoreError::Io));
}

#[tokio::test]
async fn a_stopped_one_leaves_the_file_before_it() {
    let old = fixture();
    let anh = direct("1000002");
    old.store
        .apply(vec![message(&anh, "1", 100, "một")], None)
        .await
        .unwrap();
    std::fs::write(old.file(), "bản trước").unwrap();
    let file = old.file();
    let stopped = old.store.back_up(&file, PASSWORD, ME, |_, _| false);
    assert_eq!(stopped.await, Err(StoreError::Stopped));
    assert_eq!(std::fs::read_to_string(old.file()).unwrap(), "bản trước");
    let here = std::fs::read_dir(old.folder.path()).unwrap();
    let left = here.filter(|f| {
        f.as_ref()
            .unwrap()
            .path()
            .extension()
            .is_some_and(|e| e == "part")
    });
    assert_eq!(left.count(), 0);
    let mut told = Vec::new();
    let (sender, heard) = std::sync::mpsc::channel();
    let go = move |done, all| sender.send((done, all)).is_ok();
    old.store
        .back_up(&old.file(), PASSWORD, ME, go)
        .await
        .unwrap();
    told.extend(heard);
    assert_eq!(told, [(0, 1), (1, 1)]);
}
