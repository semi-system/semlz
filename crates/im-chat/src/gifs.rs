//! Moving pictures that the service offers, from its own hosts. See
//! `contract/http/sticker/message.giphy.search.json`.

use im_model::{ErrorCode, Gif, GifTopic};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};
use url::Url;

use crate::parse::number;

/// Those for these words, or the popular ones if there are none, after the first `from`. Also tells
/// whether there are more.
pub async fn find_gifs(
    http: &HttpClient,
    session: &AuthorizedSession,
    words: &str,
    from: usize,
) -> Result<(Vec<Gif>, bool), ErrorCode> {
    let mut body = json!({"offset": from, "limit": 20});
    let words = words.trim();
    let path = if words.is_empty() {
        body["imei"] = json!(session.identity.device_id);
        "/api/message/giphy/trending"
    } else {
        body["keyword"] = json!(words);
        "/api/message/giphy/search"
    };
    let data = http
        .call(session, Service::Sticker, Method::Get, path, Some(&body))
        .await?;
    let list = data["data_list"].as_array().into_iter().flatten();
    let gifs = list.filter_map(|entry| read(http, entry)).collect();
    let more = number(&data["has_more"]).is_some_and(|more: i64| more != 0);
    Ok((gifs, more))
}

/// See `contract/http/sticker/message.giphy.cates.json`.
pub async fn gif_topics(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<GifTopic>, ErrorCode> {
    let body = json!({"offset": 0, "limit": 50});
    let path = "/api/message/giphy/cates";
    let data = http
        .call(session, Service::Sticker, Method::Get, path, Some(&body))
        .await?;
    let list = data["data_list"].as_array().into_iter().flatten();
    let topics = list.filter_map(|entry| {
        let text =
            |value: &Value| Some(value.as_str()?.trim().to_owned()).filter(|t| !t.is_empty());
        let name = text(&entry["name"])?;
        let english = text(&entry["enName"]).unwrap_or_else(|| name.clone());
        let words = entry["keywords"].as_array()?.iter().find_map(text)?;
        Some(GifTopic {
            name,
            english,
            words,
        })
    });
    Ok(topics.collect())
}

fn read(http: &HttpClient, entry: &Value) -> Option<Gif> {
    let served = |size: &Value| {
        let url = size["url"].as_str()?;
        let known = Url::parse(url).is_ok_and(|url| http.fetches_from(&url));
        known.then(|| url.to_owned())
    };
    let size = ["normal", "original", "hd"]
        .into_iter()
        .map(|name| &entry[name])
        .find(|size| served(size).is_some())?;
    let side = |name: &str| number(&size[name]).and_then(|side: i64| u32::try_from(side).ok());
    Some(Gif {
        url: served(size)?,
        preview: served(&entry["preview"]).unwrap_or_default(),
        width: side("width").unwrap_or(0),
        height: side("height").unwrap_or(0),
    })
}
