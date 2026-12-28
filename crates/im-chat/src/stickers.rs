//! See "Stickers" in docs/protocol/media.md.

use std::io::Read;

use flate2::read::GzDecoder;
use im_model::{ErrorCode, StickerId, StickerPack};
use im_transport::{AuthorizedSession, HttpClient, Method, Service};
use serde_json::{Value, json};
use url::Url;

use crate::content::STICKER_STYLE;
use crate::parse::number;

const LARGEST_CATALOG: usize = 8 << 20;

async fn ask(
    http: &HttpClient,
    session: &AuthorizedSession,
    what: &str,
    body: &Value,
) -> Result<Value, ErrorCode> {
    let path = format!("/api/message/sticker/{what}");
    let answer = http.call(session, Service::Sticker, Method::Get, &path, Some(body));
    Ok(answer.await?)
}

/// Every pack there is, those of the account first.
pub async fn sticker_packs(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<StickerPack>, ErrorCode> {
    let (list, own) = tokio::join!(
        ask(http, session, "category/list/v2", &Value::Null),
        ask(http, session, "personalized/list", &Value::Null),
    );
    let list = list?;
    let url = list["dataUrl"]
        .as_str()
        .and_then(|url| Url::parse(url).ok());
    let url = url.ok_or(ErrorCode::Rejected)?;
    let mut bytes = Vec::new();
    let status = http.download(url, |piece, _| {
        bytes.extend_from_slice(piece);
        bytes.len() <= LARGEST_CATALOG
    });
    match status.await {
        Ok(200) => {}
        Ok(_) => return Err(ErrorCode::NotFound),
        Err(_) => return Err(ErrorCode::Network),
    }
    let mut packs = read_catalog(&bytes).ok_or(ErrorCode::Rejected)?;
    // Without the account's own list the packs are only in another order.
    let own = own.unwrap_or_default();
    let own: Vec<_> = own["sticker_cates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| small(entry).or_else(|| small(&entry["cate_id"])))
        .collect();
    packs.sort_by_key(|pack| {
        own.iter()
            .position(|id| *id == pack.id)
            .unwrap_or(own.len())
    });
    Ok(packs)
}

fn read_catalog(bytes: &[u8]) -> Option<Vec<StickerPack>> {
    let mut plain = Vec::new();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let limit = LARGEST_CATALOG as u64 * 4;
        GzDecoder::new(bytes)
            .take(limit)
            .read_to_end(&mut plain)
            .ok()?;
    } else {
        plain.extend_from_slice(bytes);
    }
    let list: Value = serde_json::from_slice(&plain).ok()?;
    let packs = list.as_array()?.iter().filter_map(|entry| {
        Some(StickerPack {
            id: small(&entry["id"])?,
            name: entry["name"].as_str().unwrap_or_default().trim().to_owned(),
            icon: entry["iconUrl"].as_str().unwrap_or_default().to_owned(),
        })
    });
    let mut known = std::collections::HashSet::new();
    Some(packs.filter(|pack| known.insert(pack.id)).collect())
}

pub async fn stickers_of(
    http: &HttpClient,
    session: &AuthorizedSession,
    pack: u32,
) -> Result<Vec<StickerId>, ErrorCode> {
    let body = json!({"cid": pack.to_string()});
    let list = ask(http, session, "category/sticker_detail", &body).await?;
    let list = list.as_array().or_else(|| list["stickers"].as_array());
    Ok(read(list, "id", "cateId"))
}

pub async fn search_stickers(
    http: &HttpClient,
    session: &AuthorizedSession,
    words: &str,
) -> Result<Vec<StickerId>, ErrorCode> {
    let body = json!({"keyword": words, "imei": session.identity.device_id});
    let list = ask(http, session, "search", &body).await?;
    Ok(read(list.as_array(), "sticker_id", "cate_id"))
}

/// The words, in small letters, that the service has a few fitting stickers for.
pub async fn sticker_words(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<String>, ErrorCode> {
    let body = json!({"imei": session.identity.device_id});
    let answer = ask(http, session, "suggest/keywords", &body).await?;
    let words = answer["keywords"].as_array().into_iter().flatten();
    let words = words.filter_map(|word| Some(word.as_str()?.trim().to_lowercase()));
    Ok(words.filter(|word| !word.is_empty()).collect())
}

/// Those that fit one of [`sticker_words`].
pub async fn stickers_for(
    http: &HttpClient,
    session: &AuthorizedSession,
    word: &str,
) -> Result<Vec<StickerId>, ErrorCode> {
    let body = json!({"keyword": word, "gif": 0, "guggy": 0, "imei": session.identity.device_id});
    let answer = ask(http, session, "suggest/stickers", &body).await?;
    let list = answer["sugg_sticker"].as_array();
    Ok(read(list, "sticker_id", "cate_id"))
}

fn read(list: Option<&Vec<Value>>, id: &str, category: &str) -> Vec<StickerId> {
    let mut stickers: Vec<StickerId> = Vec::new();
    for entry in list.into_iter().flatten() {
        let Some(id) = small(&entry[id]) else {
            continue;
        };
        if stickers.iter().any(|known| known.id == id) {
            continue;
        }
        stickers.push(StickerId {
            id,
            category: small(&entry[category]).unwrap_or(0),
            style: small(&entry["type"]).unwrap_or(STICKER_STYLE),
        });
    }
    stickers
}

fn small(value: &Value) -> Option<u32> {
    number(value)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
}
