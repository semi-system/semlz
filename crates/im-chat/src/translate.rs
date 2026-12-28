//! Texts in another language. See `contract/http/ai_features/aifeatures.translate.v1.manual.json`.

use im_model::{ConversationId, ConversationKind, ErrorCode};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::json;

/// Has the service translate a text into the language with this code, such as `vi` or `en`.
pub async fn translate(
    http: &HttpClient,
    session: &AuthorizedSession,
    of: &ConversationId,
    request: u64,
    text: &str,
    into: &str,
) -> Result<String, ErrorCode> {
    let into = known(into);
    let from = language_of(text);
    // It insists on two languages, and does not mind if the first one is wrong.
    let from = match (from == into, into) {
        (false, _) => from,
        (true, "en") => "vi",
        (true, _) => "en",
    };
    let body = json!({
        "reqId": format!("pcw_{request}"), "threadId": of.remote_id, "type": u8::from(of.kind == ConversationKind::Group),
        "srcLang": from, "desLang": into, "msg": {"text": text},
    });
    let path = "/api/aifeatures/translate/v1/manual";
    let data = http
        .call(session, Service::Ai, Method::Post, path, Some(&body))
        .await?;
    let text = data["text"].as_str().unwrap_or_default().trim();
    let text = Some(text.to_owned()).filter(|text| !text.is_empty());
    text.ok_or(ErrorCode::Rejected)
}

/// The closest one that the service has.
fn known(language: &str) -> &'static str {
    match language.split(['-', '_']).next().unwrap_or_default() {
        "vi" => "vi",
        "ko" => "ko",
        "zh" if language.contains("Hant") || language.ends_with("TW") => "zh-hant",
        "zh" => "zh-hans",
        _ => "en",
    }
}

/// A guess from the letters alone.
fn language_of(text: &str) -> &'static str {
    let has = |test: fn(char) -> bool| text.chars().any(test);
    if has(|c| matches!(c, '\u{ac00}'..='\u{d7a3}' | '\u{1100}'..='\u{11ff}')) {
        "ko"
    } else if has(|c| matches!(c, '\u{4e00}'..='\u{9fff}')) {
        "zh-hans"
    } else if has(|c| {
        matches!(
            c,
            '\u{1ea0}'..='\u{1ef9}' | 'ă' | 'Ă' | 'đ' | 'Đ' | 'ơ' | 'Ơ' | 'ư' | 'Ư'
        )
    }) {
        "vi"
    } else {
        "en"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_tell_the_language() {
        for (text, language) in [
            ("Chào buổi sáng", "vi"),
            ("đi", "vi"),
            ("Good morning", "en"),
            ("안녕하세요", "ko"),
            ("早上好", "zh-hans"),
            ("123", "en"),
        ] {
            assert_eq!(language_of(text), language, "{text}");
        }
        assert_eq!(known("zh-TW"), "zh-hant");
        assert_eq!(
            [known("vi"), known("pt-BR"), known("ko")],
            ["vi", "en", "ko"]
        );
    }
}
