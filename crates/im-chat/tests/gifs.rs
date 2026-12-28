mod common;

use common::{Answer, client, start};
use im_chat::{Outgoing, SendOutcome, find_gifs, send};
use im_model::{Attachment, Content, ConversationId, ConversationKind, Gif, MessageKind};
use serde_json::{Value, json};

const SEARCH: &str = "/api/message/giphy/search";
const POPULAR: &str = "/api/message/giphy/trending";

fn entry(name: &str) -> Value {
    let size = |ending: &str| json!({"url": format!("https://g.zdn.vn/{name}.{ending}"), "width": 461, "height": 498});
    json!({"id": "1", "hd": size("gif"), "normal": size("gif"), "original": size("gif"), "preview": size("png")})
}

fn gif(name: &str) -> Gif {
    Gif {
        url: format!("https://g.zdn.vn/{name}.gif"),
        preview: format!("https://g.zdn.vn/{name}.png"),
        width: 461,
        height: 498,
    }
}

#[tokio::test]
async fn they_are_found_by_words_or_the_popular_ones_are_shown() {
    let (fake, session) = start().await;
    let mut strange = entry("c");
    for size in ["hd", "normal", "original", "preview"] {
        strange[size]["url"] = json!("https://example.com/c.gif");
    }
    let found = json!({"data_list": [entry("a"), {}, strange, entry("b")], "has_more": 0});
    fake.answer(SEARCH, Answer::Data(found));
    fake.answer(
        POPULAR,
        Answer::Data(json!({"data_list": [entry("d")], "has_more": 1})),
    );

    let found = find_gifs(&client(), &session, " mèo ", 20).await;
    assert_eq!(found, Ok((vec![gif("a"), gif("b")], false)));
    let popular = find_gifs(&client(), &session, " ", 0).await;
    assert_eq!(popular, Ok((vec![gif("d")], true)));
    let asked = json!({"keyword": "mèo", "offset": 20, "limit": 20});
    assert_eq!(fake.bodies(SEARCH), [asked]);
    let asked = json!({"offset": 0, "limit": 20, "imei": "device-0001"});
    assert_eq!(fake.bodies(POPULAR), [asked]);
}

#[tokio::test]
async fn one_is_sent_by_its_address() {
    let (fake, session) = start().await;
    let content = Content {
        kind: MessageKind::Gif,
        attachment: Some(Attachment {
            url: gif("a").url,
            thumb: gif("a").preview,
            width: 461,
            height: 498,
            ..Attachment::default()
        }),
        ..Content::default()
    };
    let common = json!({"href": gif("a").url, "thumb": gif("a").preview, "width": 461, "height": 498,
        "msg": "", "type": 0, "clientId": "99", "imei": "device-0001", "ttl": 0});
    for (kind, path, extra) in [
        (
            ConversationKind::Direct,
            "/api/message/gif",
            json!({"toid": "7"}),
        ),
        (
            ConversationKind::Group,
            "/api/group/gif",
            json!({"grid": "7", "visibility": 0}),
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
