//! What is behind a link. The service visits the page, so that this computer never connects to a
//! host that somebody else has chosen. See `contract/http/file/message.parselink.json`.

use im_model::{ErrorCode, LinkPreview};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::json;
use url::Url;

/// `None` if it is not the address of a page, or if the page says nothing about itself.
pub async fn look_at_link(
    http: &HttpClient,
    session: &AuthorizedSession,
    link: &str,
) -> Result<Option<LinkPreview>, ErrorCode> {
    let Some(page) = page(link) else {
        return Ok(None);
    };
    let body = json!({"link": page.as_str(), "version": 1, "imei": session.identity.device_id});
    let path = "/api/message/parselink";
    let data = http
        .call(session, Service::File, Method::Get, path, Some(&body))
        .await?;
    let data = &data["data"];
    let text = |name: &str| data[name].as_str().unwrap_or_default().trim().to_owned();
    let title = text("title");
    if title.is_empty() {
        return Ok(None);
    }
    let picture = text("thumb");
    let is_ours = Url::parse(&picture).is_ok_and(|url| http.fetches_from(&url));
    Ok(Some(LinkPreview {
        url: link.to_owned(),
        title,
        description: text("desc"),
        // Not what the answer calls it, because a page could pretend to be another one.
        site: site(link),
        picture: if is_ours { picture } else { String::new() },
    }))
}

/// The name of the host of a page.
pub(crate) fn site(link: &str) -> String {
    let host = page(link).and_then(|url| url.host_str().map(str::to_owned));
    host.unwrap_or_default()
}

fn page(link: &str) -> Option<Url> {
    let url = Url::parse(link).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(url)
}
