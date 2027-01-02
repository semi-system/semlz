use im_model::{
    Attachment, Content, END_TO_END, Mention, MessageKind, Quote, StickerId, Style, VANISHED,
    clean_name,
};
use im_transport::shape;
use serde_json::Value;
use url::Url;

use crate::encrypted::GLOBAL;
use crate::encrypted::looks_sealed;
use crate::parse::{id, number};

/// Nobody writes more by hand.
const MOST_STYLES: usize = 200;
pub(crate) const EVERYONE: &str = "-1";
/// Used when a sticker does not name its type.
pub(crate) const STICKER_STYLE: u32 = 7;

/// Reads what an entry of `msgs` says: see docs/protocol/media.md.
pub(crate) fn read(entry: &Value) -> Content {
    let quoted = &entry["quote"];
    let quote = quote(quoted);
    if quote.is_none() && !matches!(quoted, Value::Null) {
        log::info!("an answer names nothing: {}", shape(&unfold(quoted)));
    }
    let mentions = mentions(&entry["mentions"]);
    let words = &entry["content"];
    let words = words.as_str().or_else(|| words["title"].as_str());
    if number(&entry["isE2EE"]).unwrap_or(0) != 0 || words.is_some_and(looks_sealed) {
        return Content {
            quote,
            ..unsupported(END_TO_END)
        };
    }
    let body = &entry["content"];
    let kind = entry["msgType"].as_str().unwrap_or_default();
    let content = if body["action"] == "msginfo.actionlist" {
        // Such as that a reminder was removed. It comes as an ordinary message.
        notice(body["title"].as_str().unwrap_or_default())
    } else if kind == "chat.vanish" {
        Some(unsupported(VANISHED))
    } else if matches!(kind, "webchat" | "chat.text") {
        // With a quote or a mention the text moves into `title`.
        let text = body.as_str().or_else(|| body["title"].as_str());
        text.map(|text| Content {
            body: text.into(),
            styles: if body["action"] == "rtf" {
                styles(&body["params"])
            } else {
                Vec::new()
            },
            ..Content::default()
        })
    } else {
        let who = entry["dName"].as_str().unwrap_or_default();
        rich(kind, &unfold(body), who)
    };
    Content {
        quote,
        mentions,
        ..content.unwrap_or_else(|| unsupported(""))
    }
}

/// Reads the stored original of a message again, which an earlier version could not show.
pub fn parse_stored(raw: &str) -> Option<Content> {
    let content = read(&serde_json::from_str(raw).ok()?);
    (content.kind != MessageKind::Unsupported).then_some(content)
}

fn unsupported(why: &str) -> Content {
    Content {
        kind: MessageKind::Unsupported,
        body: why.into(),
        ..Content::default()
    }
}

/// The address of its page.
fn bank_card(content: &Value, params: &Value) -> Option<String> {
    let page = &params["pcItem"]["data_url"];
    (content["action"] == "zinstant.bankcard").then(|| address(page))?
}

/// What everybody in the group is asked to pay for, and how much each. The page only has made-up values in their place.
fn bill(content: &Value, params: &Value) -> Option<(String, u64)> {
    let is_bill = content["action"] == "zinstant.split_bill_card";
    let about = is_bill.then(|| unfold(&params["pcItem"]["bundle_data"]))?;
    let about = &about["card_info"];
    let reason = about["reason"].as_str().unwrap_or_default();
    let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    let each = number(&about["money"]).and_then(|money| u64::try_from(money).ok());
    Some((reason, each.filter(|money| *money > 0)?))
}

/// See [`MessageKind::Call`].
fn call_words(content: &Value, params: &Value) -> Option<String> {
    let action = content["action"].as_str()?.strip_prefix("recommened.")?;
    if !matches!(action, "misscall" | "calltime" | "calling" | "receivecall") {
        return None;
    }
    let by_us = &params["isCaller"];
    let by_us = by_us.as_bool().or_else(|| Some(number(by_us)? != 0));
    let by_us = by_us.unwrap_or(action == "calling");
    let end = match (action == "misscall", number(&params["reason"])) {
        (false, _) => "took",
        (_, Some(3)) => "declined",
        _ if !by_us => "missed",
        (_, Some(1)) => "busy",
        (_, Some(4 | 5)) => "cancelled",
        _ => "unanswered",
    };
    let way = if by_us { "out" } else { "in" };
    let what = if number(&params["calltype"]) == Some(1) {
        "video"
    } else {
        "audio"
    };
    Some(format!("{way} {what} {end}"))
}

/// What is to be done and when, in ms.
fn reminder(params: &Value) -> Option<(String, u64)> {
    let action = params["actions"].as_array()?.iter().find_map(|action| {
        let event = unfold(&action["data"]);
        let created = event["act"].as_str()?.starts_with("create_reminder");
        created.then(|| unfold(&event["data"]))
    })?;
    let title = unfold(&action["params"])["title"]
        .as_str()?
        .trim()
        .to_owned();
    let start = number(&action["startTime"]).and_then(|start| u64::try_from(start).ok());
    Some((title, start.filter(|start| *start > 0)?))
}

fn notice(words: &str) -> Option<Content> {
    (!words.is_empty()).then(|| Content {
        kind: MessageKind::Notice,
        body: words.into(),
        ..Content::default()
    })
}

/// Objects also come as text that contains them.
pub(crate) fn unfold(value: &Value) -> Value {
    match value.as_str() {
        Some(text) => serde_json::from_str(text).unwrap_or_default(),
        None => value.clone(),
    }
}

/// The service leaves places open in what it writes: `%1$s` stands for the first of `values`, and so on.
fn filled(words: &str, values: &[&str]) -> String {
    let mut whole = String::new();
    let mut rest = words;
    while let Some(at) = rest.find('%') {
        let (before, after) = rest.split_at(at);
        whole += before;
        let digits = after[1..].bytes().take_while(u8::is_ascii_digit).count();
        let place = after[1..=digits].parse::<usize>().ok();
        let open = place.filter(|place| *place > 0 && after[1 + digits..].starts_with("$s"));
        rest = if let Some(place) = open {
            whole += values.get(place - 1).copied().unwrap_or_default().trim();
            &after[digits + 3..]
        } else {
            whole.push('%');
            &after[1..]
        };
    }
    whole += rest;
    whole.trim().to_owned()
}

/// Where the picture lay for whoever sent it, or only that it is one. Official applications send that along by mistake.
fn is_no_caption(words: &str) -> bool {
    words == "[Hình ảnh]"
        || ["content://", "file://", "/storage/"]
            .iter()
            .any(|begin| words.starts_with(begin))
}

fn rich(kind: &str, content: &Value, who: &str) -> Option<Content> {
    let params = unfold(&content["params"]);
    let text = |name: &str| content[name].as_str().unwrap_or_default().trim().to_owned();
    let size = |name: &str| small(&params[name]);
    let first = |candidates: &[&Value]| candidates.iter().find_map(|value| address(value));
    let url = first(&[
        &content["href"],
        &content["normalUrl"],
        &content["hdUrl"],
        &content["oriUrl"],
    ]);
    let mut attachment = Attachment {
        thumb: first(&[&content["thumb"], &content["thumbUrl"]]).unwrap_or_default(),
        // Films have other names for them.
        width: Some(size("width"))
            .filter(|side| *side != 0)
            .unwrap_or_else(|| size("video_width")),
        height: Some(size("height"))
            .filter(|side| *side != 0)
            .unwrap_or_else(|| size("video_height")),
        duration_ms: size("duration"),
        ..Attachment::default()
    };
    let (kind, body) = match kind {
        "chat.photo" | "chat.doodle" => {
            let normal = url.clone();
            let best = first(&[&params["hd"], &content["hdUrl"]]);
            // Bubbles show the middle size. The very small one is too coarse even for them.
            attachment.thumb = best.as_ref().and(normal.clone()).unwrap_or_default();
            attachment.url = best.or(normal)?;
            attachment.album = id(&params["group_layout_id"]).unwrap_or_default();
            attachment.album_place = size("id_in_group");
            attachment.album_count = size("total_item_in_group");
            let words = [text("title"), text("description")];
            let is_file_name = |words: &str| url.as_ref().is_some_and(|url| url.ends_with(words));
            let caption = words
                .into_iter()
                .find(|words| !words.is_empty() && !is_file_name(words) && !is_no_caption(words));
            (MessageKind::Photo, caption.unwrap_or_default())
        }
        "chat.sticker" => {
            let sticker = StickerId {
                id: Some(small(&content["id"])).filter(|id| *id != 0)?,
                category: small(&content["catId"]),
                style: Some(small(&content["type"]))
                    .filter(|n| *n != 0)
                    .unwrap_or(STICKER_STYLE),
            };
            attachment.url = sticker_url(sticker.id);
            attachment.sticker = Some(sticker);
            (MessageKind::Sticker, String::new())
        }
        "share.file" | "chat.file" => {
            attachment.url = url?;
            attachment.size = ["fileSize", "totalSize"]
                .iter()
                .find_map(|name| number(&params[*name]))
                .map_or(0, |size| size.max(0).unsigned_abs());
            // Text stands for "none" as well.
            let checksum = params["checksum"].as_str().unwrap_or_default();
            if checksum.len() == 32 && checksum.bytes().all(|b| b.is_ascii_hexdigit()) {
                attachment.checksum = checksum.to_owned();
            }
            attachment.name = file_name(&text("title"), params["fileExt"].as_str());
            (MessageKind::File, attachment.name.clone())
        }
        "chat.voice" => {
            attachment.url = address(&params["m4a"]).or(url)?;
            (MessageKind::Voice, String::new())
        }
        "chat.video" | "chat.video.msg" => {
            attachment.url = url?;
            (MessageKind::Video, text("description"))
        }
        "chat.gif" => {
            attachment.url = url?;
            (MessageKind::Gif, String::new())
        }
        // The second one is that of a page.
        "chat.recommended"
            if content["action"] == "recommened.user" || content["action"] == "recommened.vip" =>
        {
            attachment.name = Some(text("title")).filter(|name| !name.is_empty())?;
            let mut url = url.unwrap_or_else(|| "https://zalo.me/".into());
            let is_id = |uid: &String| {
                let global = uid.strip_prefix(GLOBAL);
                let is_plain = |b: u8| {
                    b.is_ascii_digit()
                        || global.is_some() && (b.is_ascii_alphanumeric() || b == b'-')
                };
                global.unwrap_or(uid).bytes().all(is_plain)
            };
            if let Some(uid) = id(&content["params"]).filter(is_id) {
                url += &format!("#uid={uid}");
            }
            attachment.url = url;
            (MessageKind::Contact, attachment.name.clone())
        }
        "chat.recommended" if call_words(content, &params).is_some() => {
            attachment = Attachment {
                duration_ms: size("duration").saturating_mul(1000),
                ..Attachment::default()
            };
            (MessageKind::Call, call_words(content, &params)?)
        }
        "chat.link" | "chat.recommended" => {
            let action = content["action"].as_str().unwrap_or_default();
            // The same type also carries contact cards and more.
            if !matches!(action, "" | "recommened.link" | "recommened.stickerset") {
                return None;
            }
            attachment.url = url?;
            let title = params["mediaTitle"].as_str().unwrap_or_default().trim();
            attachment.name = title.to_owned();
            let words = Some(text("title")).filter(|words| !words.is_empty());
            (
                MessageKind::Link,
                words.unwrap_or_else(|| attachment.url.clone()),
            )
        }
        "chat.ecard" if reminder(&params).is_some() => {
            let (title, start) = reminder(&params)?;
            attachment = Attachment {
                name: title.clone(),
                size: start,
                ..Attachment::default()
            };
            (MessageKind::Reminder, title)
        }
        "chat.ecard" => {
            let words = [text("title"), text("description")];
            let words: Vec<_> = words.into_iter().filter(|part| !part.is_empty()).collect();
            // The picture is only decoration, and there is nothing to open.
            return notice(&words.join("\n"));
        }
        // Its other actions only tell what somebody did with it.
        "group.poll" if content["action"] == "create" => {
            let question = params["question"].as_str().unwrap_or_default().trim();
            attachment.name = Some(question.to_owned()).filter(|name| !name.is_empty())?;
            attachment.size = number(&params["pollId"])?.try_into().ok()?;
            (MessageKind::Poll, attachment.name.clone())
        }
        "group.poll" => {
            let words = &params["msg"];
            let words = words["vi"].as_str().or_else(|| words["en"].as_str())?;
            let question = params["question"].as_str().unwrap_or_default();
            return notice(&filled(words, &[who, question]));
        }
        "chat.webcontent" if bank_card(content, &params).is_some() => {
            attachment.url = bank_card(content, &params)?;
            (MessageKind::BankCard, String::new())
        }
        "chat.webcontent" | "chat.webcontent.v2" => {
            let data = unfold(&content["zinstant_data"]);
            let written = Some(&params["customMsg"]).filter(|written| !written.is_null());
            let written = written.unwrap_or(&data["customMsg"]);
            let words = &written["msg"];
            let what = words["vi"].as_str().or_else(|| words["en"].as_str())?;
            let mut marked = ["highLightsV2", "highLights"].iter();
            let marked = marked.find_map(|name| written[*name].as_array());
            let marked = marked.into_iter().flatten();
            let values: Vec<_> = marked
                .map(|one| one["dpn"].as_str().unwrap_or_default())
                .collect();
            // What is to be done, and when. The words are always in this language.
            let is_due = what.trim_start().starts_with("Nhắc hẹn:");
            let what = if is_due {
                what.replace("%1$s – %2$s", "%1$s\n%2$s")
            } else {
                what.to_owned()
            };
            if let Some((reason, each)) = bill(content, &params) {
                return Some(Content {
                    kind: MessageKind::Drawn,
                    body: format!("{}\n{reason}", filled(&what, &values)),
                    attachment: Some(Attachment {
                        name: "bill".into(),
                        size: each,
                        ..Attachment::default()
                    }),
                    ..Content::default()
                });
            }
            return notice(&filled(&what, &values)).map(|content| Content {
                kind: MessageKind::Drawn,
                attachment: is_due.then(|| Attachment {
                    name: "reminder".into(),
                    ..Attachment::default()
                }),
                ..content
            });
        }
        // What is to be done. The signs need no translation.
        "chat.todo" => {
            let words =
                Some(params["content"].as_str()?.trim()).filter(|words| !words.is_empty())?;
            let is_gone = content["action"] == "todo.delete";
            return notice(&format!("{} {words}", if is_gone { "🗑" } else { "☑" }));
        }
        "chat.list.action" => return post(content),
        "chat.location.new" | "chat.location" => {
            let degrees = |names: [&str; 2], limit: f64| {
                let value = names.iter().find_map(|name| {
                    let value = &params[*name];
                    value
                        .as_f64()
                        .or_else(|| value.as_str()?.trim().parse().ok())
                });
                value.filter(|value| value.abs() <= limit)
            };
            // The phone has shorter names for them.
            let north = degrees(["latitude", "lat"], 90.0)?;
            let east = degrees(["longitude", "lo"], 180.0)?;
            attachment.url =
                format!("https://www.google.com/maps/search/?api=1&query={north},{east}");
            attachment.name = text("description");
            (MessageKind::Location, attachment.name.clone())
        }
        _ => return None,
    };
    Some(Content {
        kind,
        body,
        attachment: Some(attachment),
        ..Content::default()
    })
}

/// What a page writes to those who follow it: a head, and maybe more to open.
fn post(content: &Value) -> Option<Content> {
    let parts = content.as_array()?;
    let text = |part: &Value, name: &str| part[name].as_str().unwrap_or_default().trim().to_owned();
    let is_head = |part: &&Value| text(part, "type").starts_with("l.a.header");
    let head = parts.iter().find(is_head)?;
    let others = parts.iter().filter(|part| !is_head(part));
    let others = others.filter_map(|part| {
        let title = Some(text(part, "title")).filter(|title| !title.is_empty())?;
        Some(match address(&part["href"]) {
            Some(url) => format!("{title}: {url}"),
            None => title,
        })
    });
    let words: Vec<_> = std::iter::once(text(head, "description"))
        .chain(others)
        .filter(|line| !line.is_empty())
        .collect();
    let (title, words) = (text(head, "title"), words.join("\n"));
    let Some(url) = address(&head["href"]) else {
        return notice(format!("{title}\n{words}").trim());
    };
    Some(Content {
        kind: MessageKind::Link,
        body: if words.is_empty() { url.clone() } else { words },
        attachment: Some(Attachment {
            thumb: address(&head["thumb"]).unwrap_or_default(),
            name: title,
            url,
            ..Attachment::default()
        }),
        ..Content::default()
    })
}

pub fn sticker_url(id: u32) -> String {
    format!("https://zalo-api.zadn.vn/api/emoticon/sticker/webpc?eid={id}&size=130")
}

fn quote(value: &Value) -> Option<Quote> {
    let quote = unfold(value);
    let text = |name: &str| quote[name].as_str().unwrap_or_default().to_owned();
    let (server_id, client_id) = (id(&quote["globalMsgId"]), id(&quote["cliMsgId"]));
    // One of the two is enough, and often only the second is there.
    if server_id.is_none() && client_id.is_none() {
        return None;
    }
    Some(Quote {
        kind: kind_from(small(&quote["cliMsgType"])),
        server_id: server_id.unwrap_or_default(),
        client_id: client_id.unwrap_or_default(),
        sender_id: id(&quote["ownerId"]).unwrap_or_default(),
        sender_name: clean_name(&text("fromD")),
        text: text("msg"),
    })
}

/// `uid` -1 stands for everyone.
fn mentions(value: &Value) -> Vec<Mention> {
    let list = unfold(value);
    let list = list.as_array().into_iter().flatten();
    list.filter_map(|entry| {
        let user_id = id(&entry["uid"])?;
        Some(Mention {
            user_id: if user_id == EVERYONE {
                String::new()
            } else {
                user_id
            },
            start: small(&entry["pos"]),
            length: Some(small(&entry["len"])).filter(|length| *length > 0)?,
        })
    })
    .collect()
}

/// See "Styled text" in docs/protocol/messages.md.
fn styles(params: &Value) -> Vec<Style> {
    let params = unfold(params);
    let list = params["styles"].as_array().into_iter().flatten();
    let read = list.filter_map(|entry| {
        let look = entry["st"].as_str()?.trim();
        let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b',');
        let is_good = !look.is_empty() && look.len() <= 60 && look.bytes().all(plain);
        Some(Style {
            start: small(&entry["start"]),
            length: Some(small(&entry["len"])).filter(|length| *length > 0)?,
            look: is_good.then(|| look.to_owned())?,
        })
    });
    read.take(MOST_STYLES).collect()
}

/// Only what could be opened safely counts as an address.
fn address(value: &Value) -> Option<String> {
    let url = Url::parse(value.as_str()?.trim()).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.into())
}

pub(crate) fn small(value: &Value) -> u32 {
    number(value)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

fn file_name(name: &str, extension: Option<&str>) -> String {
    let extension = extension.unwrap_or_default().trim_start_matches('.');
    let ending = format!(".{}", extension.to_lowercase());
    if extension.is_empty() || name.to_lowercase().ends_with(&ending) {
        name.to_owned()
    } else {
        format!("{name}.{extension}")
    }
}

/// Numbers that stand for kinds in quotes: see "Kinds of messages" in docs/protocol/media.md. The first
/// of several is the one we send.
const KINDS: [(u32, MessageKind); 10] = [
    (1, MessageKind::Text),
    (31, MessageKind::Voice),
    (32, MessageKind::Photo),
    (37, MessageKind::Photo),
    (36, MessageKind::Sticker),
    (38, MessageKind::Link),
    (40, MessageKind::Link),
    (44, MessageKind::Video),
    (46, MessageKind::File),
    (49, MessageKind::Gif),
];

pub(crate) fn kind_number(kind: MessageKind) -> u32 {
    let entry = KINDS.iter().find(|(_, other)| *other == kind);
    entry.map_or(1, |(number, _)| *number)
}

pub(crate) fn kind_from(number: u32) -> MessageKind {
    let entry = KINDS.iter().find(|(other, _)| *other == number);
    entry.map_or(MessageKind::Text, |(_, kind)| *kind)
}
