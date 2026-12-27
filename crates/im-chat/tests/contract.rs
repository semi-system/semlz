//! The recorded answers in `contract/` can be read by what reads the real ones.

use std::collections::BTreeSet;

use im_chat::{parse_messages, parse_reactions, parse_receipts, parse_typing};
use im_store::Progress;
use serde_json::Value;

/// Nobody in the samples has this one, so that everything there counts as somebody else's.
const ME: &str = "1";

fn received(frame: &str) -> Value {
    let place = format!(
        "{}/../../contract/socket/{frame}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let sample = std::fs::read_to_string(place).unwrap();
    let sample: Value = serde_json::from_str(&sample).unwrap();
    sample["received"]["data"].clone()
}

#[test]
fn messages_of_every_recorded_kind_are_understood() {
    let mut kinds = BTreeSet::new();
    for frame in ["0501-0", "0510-1", "0511-1"] {
        let data = received(frame);
        let lists = ["msgs", "groupMsgs"].map(|list| data[list].as_array().cloned());
        let entries = lists.into_iter().flatten().flatten();
        // Something was hidden on another device of ours.
        let entries = entries.filter(|entry| entry["msgType"] != "chat.delete");
        let messages = parse_messages(&data, ME, true);
        assert_eq!(messages.len(), entries.count(), "{frame}");
        // An order to take a message back is not shown.
        for message in messages.iter().filter(|message| message.recalls.is_none()) {
            assert!(!message.server_id.is_empty(), "{frame}");
            kinds.insert(format!("{:?}", message.kind));
        }
    }
    let expected = [
        "BankCard", "Contact", "File", "Location", "Notice", "Photo", "Reminder", "Sticker",
        "Text", "Voice",
    ];
    for kind in expected {
        assert!(kinds.contains(kind), "{kind} not in {kinds:?}");
    }
    assert!(!kinds.contains("Unsupported"), "{kinds:?}");
}

#[test]
fn reactions_receipts_and_typing_are_understood() {
    for frame in ["0610-1", "0612-0"] {
        assert!(!parse_reactions(&received(frame), ME).is_empty(), "{frame}");
    }
    let receipts = parse_receipts(502, 0, &received("0502-0"), ME);
    let progress: Vec<_> = receipts.iter().map(|r| r.progress).collect();
    assert_eq!(progress, [Progress::Delivered, Progress::Seen]);
    let receipts = parse_receipts(522, 0, &received("0522-0"), ME);
    let progress: Vec<_> = receipts
        .iter()
        .map(|r| (r.progress, r.people.len()))
        .collect();
    assert_eq!(progress, [(Progress::Delivered, 0), (Progress::Seen, 1)]);
    assert_eq!(parse_typing(&received("0602-0"), ME).len(), 1);
}
