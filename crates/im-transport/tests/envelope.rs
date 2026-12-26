use bytes::Bytes;
use flate2::{Compression, write::GzEncoder};
use im_crypto::{CryptoError, SessionKey};
use im_model::ErrorCode;
use im_transport::{Reply, ServiceError, open_reply};
use reqwest::header::HeaderMap;
use serde_json::{Value, json};
use std::io::Write;

fn key() -> SessionKey {
    SessionKey::from_base64("AAECAwQFBgcICQoLDA0ODw==").unwrap()
}

fn open(status: u16, body: impl Into<Bytes>) -> Result<Value, ServiceError> {
    let reply = Reply {
        status,
        headers: HeaderMap::new(),
        body: body.into(),
    };
    open_reply(&reply, |data| key().open(data))
}

#[test]
fn every_layer_is_unwrapped() {
    let data = json!({"uid": "1"});
    let inner = json!({"error_code": 0, "data": data});
    let text_inside = json!({"error_code": 0, "data": data.to_string()});
    for body in [
        inner.to_string(),
        json!({"error_code": 0, "data": key().seal(inner.to_string().as_bytes())}).to_string(),
        json!({"error_code": 0, "data": key().seal(data.to_string().as_bytes())}).to_string(),
        json!({"error_code": 0, "data": key().seal(text_inside.to_string().as_bytes())})
            .to_string(),
    ] {
        assert_eq!(open(200, body.clone()).unwrap(), data, "{body}");
    }
}

#[test]
fn unannounced_compression_is_noticed() {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder
        .write_all(br#"{"error_code":0,"data":[1]}"#)
        .unwrap();
    assert_eq!(open(200, encoder.finish().unwrap()).unwrap(), json!([1]));
}

#[test]
fn missing_data_is_null_and_lists_are_kept() {
    assert_eq!(open(200, r#"{"error_code":0}"#).unwrap(), Value::Null);
    assert_eq!(
        open(200, r#"{"error_code":0,"data":[]}"#).unwrap(),
        json!([])
    );
}

#[test]
fn errors_are_found_in_any_layer() {
    let inner = json!({"error_code": 18022, "error_message": "Invalid Signature"});
    let sealed =
        json!({"error_code": 0, "data": key().seal(inner.to_string().as_bytes())}).to_string();
    let ServiceError::Refused { code, .. } = open(200, sealed).unwrap_err() else {
        panic!()
    };
    assert_eq!(code, 18022);

    let limited = open(200, r#"{"error_code":18012,"data":{"time_left":45000}}"#).unwrap_err();
    assert_eq!(
        limited,
        ServiceError::Refused {
            code: 18012,
            data: json!({"time_left": 45000})
        }
    );
}

#[test]
fn nonsense_is_a_protocol_error_not_an_expired_session() {
    for body in [
        "",
        "<html>",
        "[]",
        r#"{"error_code":0,"data":"not sealed"}"#,
    ] {
        let error = open(200, body).unwrap_err();
        assert_eq!(error, ServiceError::Protocol, "{body}");
        assert_eq!(ErrorCode::from(error), ErrorCode::Rejected);
    }
}

#[test]
fn codes_map_to_what_the_interface_can_explain() {
    let refused = |code| {
        ErrorCode::from(ServiceError::Refused {
            code,
            data: Value::Null,
        })
    };
    assert_eq!(refused(600), ErrorCode::SessionExpired);
    assert_eq!(refused(-102), ErrorCode::SessionExpired);
    assert_eq!(refused(18012), ErrorCode::RateLimited);
    assert_eq!(refused(1), ErrorCode::Rejected);
    assert_eq!(
        ErrorCode::from(open(429, "").unwrap_err()),
        ErrorCode::RateLimited
    );
    assert_eq!(
        ErrorCode::from(open(503, "").unwrap_err()),
        ErrorCode::Network
    );
    assert_eq!(
        ErrorCode::from(open(404, "").unwrap_err()),
        ErrorCode::NotFound
    );
    let _: CryptoError = key().open("").unwrap_err();
}

#[test]
fn shapes_tell_names_and_sizes_but_no_content() {
    let answer = serde_json::json!({
        "msgs": [1, 2], "more": 0, "name": "Ánh", "1000002": {"a": 1}, "map": {"1000003": 5}, "nothing": null,
    });
    let text = im_transport::shape(&answer);
    assert_eq!(
        text,
        "6 fields: map {1}, more value, msgs [2], name text of 4, nothing null"
    );
}
