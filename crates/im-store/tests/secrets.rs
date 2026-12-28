//! Keys and sessions of encrypted conversations.

mod common;

use common::fixture;
use im_store::{SecretKey, SecretStep, Store};
use zeroize::Zeroizing;

fn key(id: u32, once: bool) -> SecretKey {
    SecretKey {
        id,
        once,
        secret: Zeroizing::new([id as u8; 32]),
    }
}

fn step(person: &str, device: u32, session: &[u8]) -> SecretStep {
    SecretStep {
        person: person.into(),
        device,
        session: Zeroizing::new(session.to_vec()),
        ..SecretStep::default()
    }
}

#[tokio::test]
async fn a_session_and_what_was_opened_are_kept_together() {
    let f = fixture();
    let keys = vec![key(11, false), key(12, true), key(13, true)];
    f.store.begin_secrets(keys.clone()).await.unwrap();
    assert_eq!(f.store.secret_keys().await.unwrap(), keys);
    assert_eq!(f.store.secret_session("2", 0).await.unwrap(), None);

    let opened = SecretStep {
        used: Some(12),
        opened: Some((b"name".to_vec(), Zeroizing::new(b"plain".to_vec()))),
        ..step("2", 0, b"one")
    };
    let steps = vec![opened, step("2", 2, b"two"), step("3", 0, b"three")];
    f.store.step_secrets(steps).await.unwrap();
    // It is there after a crash as well.
    drop(f.store);
    let store = Store::open(&f.folder.path().join("store.db"), &f.key).unwrap();
    let session = store.secret_session("2", 0).await.unwrap().unwrap();
    assert_eq!(&**session, b"one");
    assert_eq!(store.secret_devices("2").await.unwrap(), [0, 2]);
    let left: Vec<_> = store.secret_keys().await.unwrap();
    assert_eq!(left, [key(11, false), key(13, true)], "used up");
    let plain = store.secret_opened(b"name".to_vec()).await.unwrap();
    assert_eq!(&**plain.unwrap(), b"plain");
    assert_eq!(store.secret_opened(b"no".to_vec()).await.unwrap(), None);

    // The signed key is for many sessions.
    let again = SecretStep {
        used: Some(11),
        ..step("2", 0, b"four")
    };
    store.step_secrets(vec![again]).await.unwrap();
    assert_eq!(store.secret_keys().await.unwrap().len(), 2);
    let session = store.secret_session("2", 0).await.unwrap().unwrap();
    assert_eq!(&**session, b"four");
    store.forget_secret_session("2", 2).await.unwrap();
    assert_eq!(store.secret_devices("2").await.unwrap(), [0]);

    store.begin_secrets(vec![key(21, false)]).await.unwrap();
    assert!(store.secret_devices("2").await.unwrap().is_empty());
    assert_eq!(store.secret_keys().await.unwrap(), [key(21, false)]);
}

#[tokio::test]
async fn what_was_opened_does_not_pile_up() {
    let f = fixture();
    let steps = |from: u32| {
        let one = move |n: u32| SecretStep {
            opened: Some((n.to_le_bytes().to_vec(), Zeroizing::new(vec![1]))),
            ..step("2", 0, b"s")
        };
        (from..from + 1500).map(one).collect::<Vec<_>>()
    };
    f.store.step_secrets(steps(0)).await.unwrap();
    f.store.step_secrets(steps(1500)).await.unwrap();
    let found = async |n: u32| {
        let name = n.to_le_bytes().to_vec();
        f.store.secret_opened(name).await.unwrap().is_some()
    };
    assert!(!found(0).await && !found(999).await);
    assert!(found(1000).await && found(2999).await);
}
