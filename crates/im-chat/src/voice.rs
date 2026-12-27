//! Reading what was said in a voice message. See `contract/http/ai_features/aifeatures.voice2text.json`.

use im_model::ErrorCode;
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};

/// The answer to a request, which comes over the socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub request: String,
    /// `None` if the service could not do it. Empty if it made out no words.
    pub text: Option<String>,
}

/// Has the service listen to one of its own recordings. Returns the name of the request.
pub async fn ask_what_was_said(
    http: &HttpClient,
    session: &AuthorizedSession,
    url: &str,
) -> Result<String, ErrorCode> {
    let path = "/api/aifeatures/voice2text";
    let body = json!({"url": url});
    let data = http
        .call(session, Service::Ai, Method::Post, path, Some(&body))
        .await?;
    let request = data["req_id"].as_str().filter(|id| !id.is_empty());
    Ok(request.ok_or(ErrorCode::Rejected)?.to_owned())
}

/// `content` is that of one control.
pub(crate) fn heard(content: &Value) -> Option<Heard> {
    if content["act_type"] != "voice2text" || content["act"] != "convert_finish" {
        return None;
    }
    let data = crate::content::unfold(&content["data"]);
    let text = data["text"].as_str().unwrap_or_default().trim();
    Some(Heard {
        request: data["req_id"].as_str()?.to_owned(),
        text: (data["err"] == 0).then(|| text.to_owned()),
    })
}
