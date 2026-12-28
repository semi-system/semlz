mod common;

use common::{Answer, client, start};
use im_chat::{Outgoing, SendOutcome, look_at_link, send};
use im_model::{Attachment, Content, ConversationId, ConversationKind, LinkPreview, MessageKind};
use serde_json::{Value, json};

const LOOK: &str = "/api/message/parselink";
const PAGE: &str = "https://example.com/news?q=1";

fn answer(thumb: &str) -> Answer {
    Answer::Data(json!({"error_maps": {}, "data": {
        "title": " A page ", "desc": "What it is about", "src": "example.com", "href": PAGE,
        "thumb": thumb, "media": {"type": 0, "artist": "", "streamUrl": "", "stream_icon": ""},
    }}))
}

#[tokio::test]
async fn the_service_looks_at_the_page() {
    let (fake, session) = start().await;
    fake.answer(LOOK, answer("https://photo-link.zdn.vn/1.jpg"));

    let seen = look_at_link(&client(), &session, PAGE).await.unwrap();

    let wanted = LinkPreview {
        url: PAGE.into(),
        title: "A page".into(),
        description: "What it is about".into(),
        site: "example.com".into(),
        picture: "https://photo-link.zdn.vn/1.jpg".into(),
    };
    assert_eq!(seen, Some(wanted));
    assert_eq!(
        fake.bodies(LOOK),
        [json!({"link": PAGE, "version": 1, "imei": "device-0001"})]
    );
}

#[tokio::test]
async fn a_picture_on_a_strange_host_is_left_out() {
    let (fake, session) = start().await;
    for strange in [
        "https://example.com/1.jpg",
        "https://zdn.vn.example.com/1.jpg",
        "http://photo-link.zdn.vn/1.jpg",
        "file:///etc/passwd",
        "nonsense",
    ] {
        fake.answer(LOOK, answer(strange));
        let seen = look_at_link(&client(), &session, PAGE).await.unwrap();
        assert_eq!(seen.unwrap().picture, "", "{strange}");
    }
}

#[tokio::test]
async fn a_page_without_a_title_has_no_preview() {
    let (fake, session) = start().await;
    for empty in [json!({"title": " ", "href": PAGE}), json!({}), Value::Null] {
        fake.answer(LOOK, Answer::Data(json!({"data": empty})));
        assert_eq!(look_at_link(&client(), &session, PAGE).await, Ok(None));
    }
}

#[tokio::test]
async fn only_addresses_of_pages_are_looked_at() {
    let (fake, session) = start().await;
    for other in ["file:///etc/passwd", "javascript:alert(1)", "example", ""] {
        assert_eq!(look_at_link(&client(), &session, other).await, Ok(None));
    }
    assert!(fake.bodies(LOOK).is_empty());
}

#[tokio::test]
async fn a_link_is_sent_with_its_title_and_picture() {
    let (fake, session) = start().await;
    let content = Content {
        kind: MessageKind::Link,
        body: format!("Look: {PAGE}"),
        attachment: Some(Attachment {
            url: PAGE.into(),
            name: "A page".into(),
            thumb: "https://photo-link.zdn.vn/1.jpg".into(),
            ..Attachment::default()
        }),
        ..Content::default()
    };
    let common = json!({
        "msg": format!("Look: {PAGE}"), "href": PAGE, "src": "example.com", "title": "A page", "desc": "",
        "thumb": "https://photo-link.zdn.vn/1.jpg", "type": 0, "media": "{}", "language": "vi",
        "clientId": 99, "imei": "device-0001", "ttl": 0,
    });
    for (kind, path, extra) in [
        (
            ConversationKind::Direct,
            "/api/message/link",
            json!({"toId": "7", "mentionInfo": ""}),
        ),
        (
            ConversationKind::Group,
            "/api/group/sendlink",
            json!({"grid": "7", "mentionInfo": "[]"}),
        ),
    ] {
        fake.answer(path, Answer::Data(json!({"msgId": "1"})));
        let to = ConversationId {
            kind,
            remote_id: "7".into(),
        };
        let message = Outgoing {
            to: &to,
            client_id: 99,
            content: &content,
            quoted: None,
            upload: None,
            lifetime_ms: 0,
        };
        let sent = send(&client(), &session, &message).await;
        assert!(matches!(sent, SendOutcome::Accepted { .. }), "{sent:?}");
        let mut wanted = common.clone();
        wanted
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        assert_eq!(fake.bodies(path), [wanted]);
    }
}
