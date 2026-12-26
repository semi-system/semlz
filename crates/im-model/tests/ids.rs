use std::collections::HashSet;

use im_model::{AccountId, ConversationId, ConversationKind};

#[test]
fn account_id_round_trips_through_hex() {
    let id = AccountId::random();
    let text = id.to_string();

    assert_eq!(text.len(), 32);
    assert!(text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
    assert_eq!(text.parse::<AccountId>().unwrap(), id);
}

#[test]
fn account_id_rejects_wrong_length() {
    assert!("abc".parse::<AccountId>().is_err());
    assert!("".parse::<AccountId>().is_err());
    assert!("0".repeat(34).parse::<AccountId>().is_err());
}

#[test]
fn account_id_rejects_non_hex_and_multibyte_text() {
    assert!("g".repeat(32).parse::<AccountId>().is_err());
    // 32 bytes long, but not on two-byte character boundaries.
    let text = "aĐb".repeat(8);
    assert_eq!(text.len(), 32);
    assert!(text.parse::<AccountId>().is_err());
    assert!("+1".repeat(16).parse::<AccountId>().is_err());
}

#[test]
fn random_ids_differ() {
    let ids: HashSet<_> = (0..1000).map(|_| AccountId::random()).collect();
    assert_eq!(ids.len(), 1000);
}

#[test]
fn same_remote_id_in_direct_and_group_are_distinct() {
    let direct = ConversationId {
        kind: ConversationKind::Direct,
        remote_id: "42".into(),
    };
    let group = ConversationId {
        kind: ConversationKind::Group,
        remote_id: "42".into(),
    };

    assert_ne!(direct, group);
    assert_eq!(HashSet::from([direct, group]).len(), 2);
}
