use im_chat::parse_messages;
use im_model::{ConversationId, ConversationKind, END_TO_END, MessageKind};
use im_store::IncomingMessage;
use serde_json::{Value, json};

const ME: &str = "1000001";

fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../docs/protocol/fixtures/messages.json"
    ))
    .unwrap()
}

fn by_id(id: &str) -> IncomingMessage {
    parse_messages(&fixture(), ME, true)
        .into_iter()
        .find(|m| m.server_id == id)
        .unwrap()
}

fn conversation(kind: ConversationKind, id: &str) -> ConversationId {
    ConversationId {
        kind,
        remote_id: id.into(),
    }
}

#[test]
fn incoming_and_outgoing_belong_to_the_other_person() {
    let (theirs, ours) = (by_id("5001"), by_id("5002"));
    let ánh = conversation(ConversationKind::Direct, "1000002");
    assert_eq!((&theirs.conversation, theirs.outgoing), (&ánh, false));
    assert_eq!((&ours.conversation, ours.outgoing), (&ánh, true));
    assert_eq!(
        (&*theirs.body, &*theirs.sender_name, theirs.ts_ms),
        ("Chào bạn 👋", "Đỗ Ngọc Ánh", 1_766_700_000_001)
    );
    assert_eq!(
        (ours.client_id, ours.ts_ms),
        (Some(1_766_700_000_002), 1_766_700_000_002),
        "numbers and text are equal"
    );
    assert!(theirs.live && theirs.raw.is_none());
}

#[test]
fn group_messages_use_the_group_not_the_sender() {
    let (theirs, ours) = (by_id("6001"), by_id("6002"));
    let group = conversation(ConversationKind::Group, "2000001");
    assert_eq!(
        (&theirs.conversation, &*theirs.sender_id, theirs.outgoing),
        (&group, "1000003", false)
    );
    assert_eq!(
        (&ours.conversation, ours.outgoing),
        (&group, true),
        "our own id also means us"
    );
}

#[test]
fn text_with_mentions_or_quotes_is_still_text() {
    let message = by_id("5003");
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::Text, "@Thử xem giúp")
    );
}

#[test]
fn what_we_cannot_show_is_replaced_and_kept() {
    let mut place = fixture();
    let entry = place["msgs"].as_array_mut().unwrap();
    entry.retain(|entry| entry["msgId"] == "5004");
    entry[0]["msgType"] = json!("chat.location.new");
    let place = parse_messages(&place, ME, true).remove(0);
    assert_eq!((place.kind, &*place.body), (MessageKind::Unsupported, ""));
    let raw: Value = serde_json::from_str(place.raw.as_deref().unwrap()).unwrap();
    assert_eq!(raw["content"]["href"], "https://photo.zdn.vn/gia.jpg");

    let secret = by_id("5005");
    assert_eq!(secret.kind, MessageKind::Unsupported);
    assert_eq!(secret.body, END_TO_END);
    assert!(secret.raw.is_some());
}

#[test]
fn unusable_entries_do_not_drop_the_rest() {
    assert_eq!(parse_messages(&fixture(), ME, true).len(), 7);
    let broken = json!({"msgs": [
        {"msgId": "1"}, {"msgId": "2", "uidFrom": "5", "ts": "soon", "msgType": "webchat", "content": "x"},
        {"msgId": "3", "uidFrom": "0", "idTo": "0", "ts": 1, "msgType": "webchat", "content": "x"},
        {"msgId": "4", "uidFrom": "5", "ts": 1, "msgType": "webchat", "content": "đọc được"}]});
    let read = parse_messages(&broken, ME, true);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].body, "đọc được");
    for nothing in [json!(null), json!([]), json!({"msgs": 5}), json!("x")] {
        assert!(parse_messages(&nothing, ME, true).is_empty());
    }
}

#[test]
fn a_recall_names_the_message_it_takes_back() {
    let event = |content: Value| {
        let data = json!({"msgs": [{
            "msgId": "9001", "cliMsgId": "77", "uidFrom": "1000002", "idTo": ME, "dName": "Ánh",
            "ts": 5, "msgType": "chat.undo", "content": content,
        }]});
        parse_messages(&data, ME, true).pop().unwrap().recalls
    };
    let both =
        event(json!({"globalMsgId": 5001, "cliMsgId": "1766700000001", "deleteMsg": 1})).unwrap();
    assert_eq!(both.server_id.as_deref(), Some("5001"));
    assert_eq!(both.client_id, Some(1_766_700_000_001));

    let as_text = event(json!(r#"{"msgId": "5001", "cliMsgId": 0}"#)).unwrap();
    assert_eq!(
        (as_text.server_id.as_deref(), as_text.client_id),
        (Some("5001"), None)
    );

    let unclear = event(json!({"other": 1}));
    assert!(unclear.is_none(), "kept as a message we do not understand");
}

#[test]
fn a_deletion_for_everyone_takes_the_message_back() {
    // The official client treats "chat.delete.everyone" like a recall: the message goes for all.
    let data = json!({"msgs": [{
        "msgId": "9003", "cliMsgId": "78", "uidFrom": "1000002", "idTo": ME, "dName": "Ánh",
        "ts": 6, "msgType": "chat.delete.everyone",
        "content": {"globalMsgId": 5002, "cliMsgId": "1766700000002"},
    }]});
    let read = parse_messages(&data, ME, true);
    assert_eq!(read.len(), 1, "it is not shown as its own message");
    let recalls = read[0]
        .recalls
        .as_ref()
        .expect("it names the message it removes");
    assert_eq!(recalls.server_id.as_deref(), Some("5002"));
    assert_eq!(recalls.client_id, Some(1_766_700_000_002));
}

#[test]
fn a_deletion_on_another_device_is_not_a_message() {
    let data = json!({"msgs": [{
        "msgId": "9002", "uidFrom": "0", "idTo": "1000002", "ts": 5, "msgType": "chat.delete",
        "content": "[{\"globalDelMsgId\": 5001}]",
    }]});
    assert!(parse_messages(&data, ME, true).is_empty());
}

#[test]
fn a_message_may_have_a_lifetime() {
    let lifetime = |ttl: Value| {
        let entry = json!({"msgId": "1", "uidFrom": "1000002", "idTo": ME, "ts": 5, "msgType": "webchat",
            "content": "a", "ttl": ttl});
        parse_messages(&json!({"msgs": [entry]}), ME, true)[0].lifetime_ms
    };
    assert_eq!(lifetime(json!(86_400_000)), 86_400_000);
    assert_eq!(lifetime(json!("86400000")), 86_400_000);
    for none in [json!(0), json!(null), json!(-1), json!("x")] {
        assert_eq!(lifetime(none.clone()), 0, "{none}");
    }
}
