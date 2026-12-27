mod common;

use common::{Answer, client, start};
use im_chat::{quick_messages, remove_quick_message, save_quick_message};
use im_model::{ErrorCode, QuickMessage};
use serde_json::json;

const LIST: &str = "/api/quickmessage/list";
const CREATE: &str = "/api/quickmessage/create";
const UPDATE: &str = "/api/quickmessage/update";
const DELETE: &str = "/api/quickmessage/delete";

fn quick(id: i64, keyword: &str, text: &str) -> QuickMessage {
    QuickMessage {
        id,
        keyword: keyword.into(),
        text: text.into(),
    }
}

#[tokio::test]
async fn prepared_texts_are_read_without_those_that_are_pictures() {
    let (fake, session) = start().await;
    fake.answer(
        LIST,
        Answer::Data(json!({"cursor": 1, "version": 3, "items": [
            {"id": 1, "keyword": "chao", "type": 0, "media": null, "message": {"title": "Chào bạn", "params": null}},
            {"id": 2, "keyword": "anh", "type": 1, "media": {"items": []}, "message": {"title": "Ảnh", "params": ""}},
            {"id": 3, "keyword": "rong", "type": 0, "message": {"title": " "}}, {}]})),
    );
    let list = quick_messages(&client(), &session).await.unwrap();
    assert_eq!(list, [quick(1, "chao", "Chào bạn")]);
}

#[tokio::test]
async fn they_are_made_changed_and_removed() {
    let (fake, session) = start().await;
    for path in [CREATE, UPDATE, DELETE] {
        fake.answer(path, Answer::Data(json!({"version": 4})));
    }
    let (http, session) = (client(), session);
    save_quick_message(&http, &session, &quick(0, " chao ", "Chào\nbạn "))
        .await
        .unwrap();
    save_quick_message(&http, &session, &quick(7, "chao", "Chào"))
        .await
        .unwrap();
    remove_quick_message(&http, &session, 7).await.unwrap();
    let device = &session.identity.device_id;
    assert_eq!(
        fake.bodies(CREATE),
        [
            json!({"keyword": "chao", "message": {"title": "Chào\nbạn", "params": ""}, "type": 0, "imei": device})
        ]
    );
    assert_eq!(
        fake.bodies(UPDATE),
        [
            json!({"itemId": 7, "keyword": "chao", "message": {"title": "Chào", "params": ""}, "type": 0})
        ]
    );
    assert_eq!(fake.bodies(DELETE), [json!({"itemIds": [7]})]);

    for (keyword, text) in [
        ("", "a"),
        ("hai từ", "a"),
        (&*"a".repeat(21), "a"),
        ("a", " "),
    ] {
        let saved = save_quick_message(&http, &session, &quick(0, keyword, text)).await;
        assert_eq!(saved, Err(ErrorCode::Rejected), "{keyword}");
    }
    assert_eq!(fake.bodies(CREATE).len(), 1);
}
