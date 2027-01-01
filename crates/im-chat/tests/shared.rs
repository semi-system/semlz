mod common;

use common::{Answer, client, start};
use im_chat::{gif_topics, shared_in_group};
use im_model::{ErrorCode, GifTopic, MessageKind};
use serde_json::{Value, json};

const LIST: &str = "/api/mediastore/list";

/// The entries of the recorded sample that are of this kind, with an address that files may come from.
fn recorded(kind: &str) -> Vec<Value> {
    let sample = include_str!("../../../contract/http/media_store/mediastore.list.json");
    let sample: Value = serde_json::from_str(sample).unwrap();
    let all = sample["response"]["items"].as_array().unwrap().clone();
    all.into_iter().filter(|e| e["type"] == kind).collect()
}

#[tokio::test]
async fn files_come_in_pages() {
    let (fake, session) = start().await;
    let mut strange = recorded("file").remove(0);
    strange["src_url"] = json!("https://example.com/x");
    let mut nameless = recorded("file").remove(0);
    nameless["global_msg_id"] = json!(0);
    let mut items = recorded("file");
    items.extend([strange, nameless, json!({})]);
    fake.answer(
        LIST,
        Answer::Data(json!({"items": items, "last_id": 70, "has_more": 1})),
    );

    let look =
        async |from| shared_in_group(&client(), &session, "9", MessageKind::File, from).await;
    let (rows, next) = look(None).await.unwrap();
    assert_eq!((rows.len(), next.as_deref()), (1, Some("70")));
    let file = rows[0].attachment.as_ref().unwrap();
    assert_eq!((rows[0].kind, file.size), (MessageKind::File, 1024));
    assert_eq!(rows[0].server_id.as_deref(), Some("1000000000071"));
    assert!(rows[0].local_id < 0 && !rows[0].outgoing);
    // A page that leads to itself is the last one.
    assert_eq!(look(Some("70")).await.unwrap().1, None);
    let first = json!({"media_type": "file", "group_id": "9", "limit": 50, "imei": "device-0001"});
    let mut second = first.clone();
    second["last_id"] = json!("70");
    assert_eq!(fake.bodies(LIST), [first, second]);

    fake.answer(LIST, Answer::Error(114));
    assert_eq!(look(None).await, Err(ErrorCode::Rejected));
}

#[tokio::test]
async fn links_lead_anywhere_but_only_to_pages() {
    let (fake, session) = start().await;
    let mut odd = recorded("link").remove(0);
    odd["src_url"] = json!("file:///etc/passwd");
    let mut items = recorded("link");
    items.push(odd);
    fake.answer(LIST, Answer::Data(json!({"items": items, "has_more": 0})));
    let found = shared_in_group(&client(), &session, "9", MessageKind::Link, None).await;
    let (rows, next) = found.unwrap();
    assert_eq!((rows.len(), next), (1, None));
    assert_eq!(rows[0].body, "https://example.com/");
}

#[tokio::test]
async fn topics_have_words_without_blanks() {
    let (fake, session) = start().await;
    let list = json!([
        {"name": "Chào", "enName": "Hello", "keywords": ["   ", "  hello  ", "hi"]},
        {"name": "Yêu", "keywords": ["love"]},
        {"name": "Nothing", "keywords": []},
        {},
    ]);
    fake.answer(
        "/api/message/giphy/cates",
        Answer::Data(json!({"data_list": list, "has_more": 0})),
    );
    let topic = |name: &str, english: &str, words: &str| GifTopic {
        name: name.into(),
        english: english.into(),
        words: words.into(),
    };
    let found = gif_topics(&client(), &session).await.unwrap();
    assert_eq!(
        found,
        [topic("Chào", "Hello", "hello"), topic("Yêu", "Yêu", "love")]
    );
}
