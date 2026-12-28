mod common;

use common::{Answer, client, start};
use im_chat::translate;
use im_model::{ConversationId, ConversationKind, ErrorCode};
use serde_json::json;

const PATH: &str = "/api/aifeatures/translate/v1/manual";

fn of(kind: ConversationKind) -> ConversationId {
    ConversationId {
        kind,
        remote_id: "7".into(),
    }
}

#[tokio::test]
async fn a_text_is_translated_between_two_different_languages() {
    let (fake, session) = start().await;
    let answer =
        json!({"metadata": {"immutableItems": []}, "reqId": "pcw_9", "text": " Chào buổi sáng "});
    fake.answer(PATH, Answer::Data(answer));
    let (direct, group) = (of(ConversationKind::Direct), of(ConversationKind::Group));
    let text = translate(&client(), &session, &direct, 9, "Good morning", "vi").await;
    assert_eq!(text.as_deref(), Ok("Chào buổi sáng"));
    translate(&client(), &session, &group, 9, "Chào", "en")
        .await
        .unwrap();
    let body = |kind: u8, from: &str, into: &str, text: &str| json!({"reqId": "pcw_9", "threadId": "7", "type": kind, "srcLang": from, "desLang": into, "msg": {"text": text}});
    assert_eq!(
        fake.bodies(PATH),
        [
            body(0, "en", "vi", "Good morning"),
            body(1, "vi", "en", "Chào")
        ]
    );
}

#[tokio::test]
async fn an_empty_answer_is_a_failure() {
    let (fake, session) = start().await;
    fake.answer(PATH, Answer::Data(json!({"text": ""})));
    let direct = of(ConversationKind::Direct);
    let text = translate(&client(), &session, &direct, 1, "x", "vi").await;
    assert_eq!(text, Err(ErrorCode::Rejected));
}
