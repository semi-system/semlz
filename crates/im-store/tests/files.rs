mod common;

use std::fs;
use std::time::{Duration, Instant};

use common::{direct, fixture, message};
use im_store::{DbKey, Store, StoreError};

const SECRET: &str = "matkhau-rat-bi-mat";

#[tokio::test]
async fn files_have_no_plain_text() {
    let f = fixture();
    let a = direct("1234567");
    f.store
        .apply(vec![message(&a, "1", 1, SECRET)], None)
        .await
        .unwrap();
    let check = |when: &str| {
        let mut files = 0;
        for entry in fs::read_dir(f.folder.path()).unwrap() {
            let path = entry.unwrap().path();
            let bytes = fs::read(&path).unwrap();
            for needle in [
                SECRET.as_bytes(),
                b"1234567",
                b"SQLite format 3",
                b"CREATE TABLE",
            ] {
                assert!(
                    !bytes.windows(needle.len()).any(|w| w == needle),
                    "{when}: {path:?}"
                );
            }
            files += 1;
        }
        files
    };
    assert!(
        check("open") >= 2,
        "the write-ahead log must have been checked too"
    );
    f.store.clone().close().await.unwrap();
    assert!(check("closed") >= 1);
}

#[tokio::test]
async fn wrong_key_is_reported_and_changes_nothing() {
    let f = fixture();
    let path = f.folder.path().join("store.db");
    f.store
        .apply(vec![message(&direct("7"), "1", 1, "a")], None)
        .await
        .unwrap();
    f.store.close().await.unwrap();
    let before = fs::read(&path).unwrap();

    assert_eq!(
        Store::open(&path, &DbKey::random()).err(),
        Some(StoreError::WrongKey)
    );

    assert!(fs::read(&path).unwrap() == before, "the file was changed");
    let store = Store::open(&path, &f.key).unwrap();
    assert_eq!(store.conversations().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_newer_schema_is_refused_untouched() {
    let f = fixture();
    let path = f.folder.path().join("store.db");
    f.store.close().await.unwrap();
    im_store::testing::set_schema_version(&path, &f.key, 999);
    let before = fs::read(&path).unwrap();
    assert_eq!(
        Store::open(&path, &f.key).err(),
        Some(StoreError::NewerSchema(999))
    );
    assert!(fs::read(&path).unwrap() == before, "the file was changed");
}

#[tokio::test]
async fn reopening_keeps_everything() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(vec![message(&a, "1", 1, "còn đây")], None)
        .await
        .unwrap();
    f.store.close().await.unwrap();
    let store = Store::open(&f.folder.path().join("store.db"), &f.key).unwrap();
    assert_eq!(store.window(&a, None, 1).await.unwrap()[0].body, "còn đây");
}

#[tokio::test]
async fn a_closed_store_answers_with_an_error() {
    let f = fixture();
    let copy = f.store.clone();
    f.store.close().await.unwrap();
    assert_eq!(copy.conversations().await.err(), Some(StoreError::Closed));
    assert_eq!(
        copy.apply(vec![], None).await.err(),
        Some(StoreError::Closed)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn readers_are_not_blocked_by_a_large_write() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(vec![message(&a, "first", 0, "a")], None)
        .await
        .unwrap();
    let writer = f.store.clone();
    let conversation = a.clone();
    let start = Instant::now();
    let write = tokio::spawn(async move {
        let batch = (1..=20_000)
            .map(|n| message(&conversation, &n.to_string(), n, "nội dung tin nhắn"))
            .collect();
        writer.apply(batch, None).await.unwrap();
    });
    let mut slowest = Duration::ZERO;
    let mut reads = 0;
    while !write.is_finished() {
        let read = Instant::now();
        f.store.window(&a, None, 50).await.unwrap();
        slowest = slowest.max(read.elapsed());
        reads += 1;
    }
    write.await.unwrap();
    // A blocked reader would wait for as long as the write takes, on a fast machine or a slow one.
    let whole = start.elapsed();
    assert!(
        reads > 3 && slowest < whole / 4,
        "{reads} reads, slowest {slowest:?} of {whole:?}"
    );
}

#[test]
fn keys_are_hidden_and_differ() {
    assert_ne!(*DbKey::random().to_bytes(), *DbKey::random().to_bytes());
    assert_eq!(format!("{:?}", DbKey::random()), "DbKey(..)");
}

#[tokio::test]
async fn wrong_key_leaves_an_unfinished_log_alone() {
    let f = fixture();
    f.store
        .apply(vec![message(&direct("7"), "1", 1, "a")], None)
        .await
        .unwrap();
    // What the disk looks like after a crash: the files of a database that is still open.
    let crashed = tempfile::tempdir().unwrap();
    for name in ["store.db", "store.db-wal"] {
        fs::copy(f.folder.path().join(name), crashed.path().join(name)).unwrap();
    }
    let read = |name| fs::read(crashed.path().join(name)).unwrap();
    let before = (read("store.db"), read("store.db-wal"));
    let path = crashed.path().join("store.db");

    assert_eq!(
        Store::open(&path, &DbKey::random()).err(),
        Some(StoreError::WrongKey)
    );

    assert!(
        (read("store.db"), read("store.db-wal")) == before,
        "the files were changed"
    );
    let store = Store::open(&path, &f.key).unwrap();
    assert_eq!(store.conversations().await.unwrap().len(), 1);
}

#[tokio::test]
async fn closing_folds_the_log_into_the_database() {
    let f = fixture();
    f.store
        .apply(vec![message(&direct("7"), "1", 1, "a")], None)
        .await
        .unwrap();
    f.store.close().await.unwrap();
    assert!(!f.folder.path().join("store.db-wal").exists());
}

#[tokio::test]
async fn a_database_from_the_first_version_is_brought_up_to_date() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(vec![message(&a, "1", 10, "từ bản cũ")], None)
        .await
        .unwrap();
    let path = f.folder.path().join("store.db");
    f.store.close().await.unwrap();
    im_store::testing::back_to_version_1(&path, &f.key);

    let store = Store::open(&path, &f.key).unwrap();
    let rows = store.window(&a, None, 10).await.unwrap();
    assert_eq!((&*rows[0].body, rows[0].recalled), ("từ bản cũ", false));
}
