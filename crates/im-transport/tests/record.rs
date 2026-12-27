//! What is recorded for `contract/` must show the form of an exchange and nothing about anybody.
#![cfg(feature = "record")]

use im_transport::record::{Masker, exchange, keep_in, merge};
use serde_json::{Value, json};

fn mask(value: Value) -> Value {
    Masker::default().mask(&value)
}

#[test]
fn nothing_personal_is_left() {
    let content =
        r#"{"title":"Đi ăn không","href":"https://photo-stal-9.zdn.vn/a/b/secret.jpg?key=abcd"}"#;
    let masked = mask(json!({
        "uidFrom": "7364518290011223344", "idTo": 7364518290011223355_u64, "dName": "Nguyễn Văn A",
        "phoneNumber": "+84912345678", "phone": "0912345678", "email": "a@b.vn", "dob": 1041379200, "sdob": "01/01/2003",
        "content": content, "zpw_enk": "q83vEjRWeJCrze8SNFZ4kA==", "msgType": "chat.photo",
        "gridVerMap": {"5523456789012345678": "17"}, "conversations": ["u7364518290011223344"],
        "Tên riêng": 1, "lat": 10.762622, "other": "https://my.site.vn/tai-lieu.pdf",
    }));
    let text = masked.to_string();
    for secret in [
        "7364518290",
        "5523456789",
        "Nguyễn",
        "912345678",
        "a@b",
        "1041379200",
        "2003",
        "ăn",
        "secret",
        "abcd",
        "q83v",
        "Tên",
        "762",
        "my.site",
        "tai-lieu",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn the_form_stays() {
    let masked = mask(json!({
        "error_code": 0, "more": true, "nothing": null, "empty": "", "status": 1,
        "msgType": "webchat", "rIcon": "/-heart", "dName": "An Bình",
        "content": "{\"title\":\"ab\",\"n\":3}",
        "href": "https://f9-zpg.zadn.vn/x/y.jpg?z=1", "size": 45306, "ts": "1766812345678", "at": 1766812345,
    }));
    assert_eq!(
        masked,
        json!({
            "error_code": 0, "more": true, "nothing": null, "empty": "", "status": 1,
            "msgType": "webchat", "rIcon": "/-heart", "dName": "<chuỗi 7>",
            "content": "{\"n\":3,\"title\":\"<chuỗi 2>\"}",
            "href": "https://x.zadn.vn/x.jpg", "size": 10002, "ts": "1700000000003", "at": 1700000001,
        })
    );
}

#[test]
fn the_same_person_stays_the_same() {
    let mut masker = Masker::default();
    let first =
        masker.mask(&json!({"uidFrom": "7364518290011223344", "conv": "u7364518290011223344"}));
    let later =
        masker.mask(&json!({"idTo": 7364518290011223344_u64, "other": "7364518290011223399"}));
    assert_eq!(first["uidFrom"], "1000000000000000001");
    assert_eq!(first["conv"], "u1000000000000000001");
    assert_eq!(later["idTo"], 1000000000000000001_u64);
    assert_ne!(later["other"], first["uidFrom"]);
}

#[test]
fn lists_keep_one_entry_of_each_kind() {
    let message = |kind: &str, extra: Value| {
        let mut message = json!({"msgType": kind, "msgId": "7364518290011"});
        message
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        message
    };
    let masked = mask(json!({
        "msgs": [
            message("webchat", json!({"content": "một"})), message("webchat", json!({"content": "hai", "quote": {"ownerId": 5}})),
            message("chat.photo", json!({"content": {"href": ""}})),
        ],
        "ids": ["1", "2", "3"], "byId": {"7364518290011": {"a": 1}, "7364518290012": {"b": 2}},
    }));
    assert_eq!(masked["msgs"].as_array().unwrap().len(), 2);
    assert_eq!(
        masked["msgs"][0]["quote"],
        json!({"ownerId": 5}),
        "seen in the second one"
    );
    assert_eq!(masked["ids"], json!(["1", "2"]));
    assert_eq!(masked["byId"], json!({"1000000000001": {"a": 1, "b": 2}}));
}

#[test]
fn later_samples_fill_gaps() {
    let merged = merge(
        json!({"a": null, "list": [], "kept": "x", "text": "{\"p\":1}"}),
        json!({"a": 4, "list": [{"k": 1}], "kept": "y", "new": true, "text": "{\"q\":2}"}),
    );
    let expected =
        json!({"a": 4, "list": [{"k": 1}], "kept": "x", "new": true, "text": "{\"p\":1,\"q\":2}"});
    assert_eq!(merged, expected);
}

#[test]
fn exchanges_are_written_with_their_place_but_without_their_content() {
    let folder = tempfile::tempdir().unwrap();
    keep_in(folder.path());
    let request = |text: &str| json!({"service": "chat", "path": "/api/message/sms", "params": {"toid": "7364518290011", "message": text}});
    exchange(
        "sms",
        || request("bí mật"),
        Ok(&json!({"msgId": "7364518290022", "queue": {"510_1": 1}})),
    );
    exchange("sms", || request("nữa"), Err(-1));
    let written = std::fs::read_to_string(folder.path().join("sms.json")).unwrap();
    let written: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(
        written,
        json!({
            "request": {"service": "chat", "path": "/api/message/sms", "params": {"toid": "1000000000001", "message": "<chuỗi 6>"}},
            "response": {"msgId": "1000000000002", "queue": {"510_1": 1}}, "errors": [-1],
        })
    );
}
