//! How the user has arranged the conversations: pinned, silenced, labelled. See
//! `contract/http/{conversation,profile,label}`.

use im_model::{Arrangement, Aside, ConversationId, ConversationKind, ErrorCode, Hidden, Label};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError, shape};
use md5::{Digest, Md5};
use serde_json::{Value, json};

/// Something about a label itself. Colours are written as `#rrggbb`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LabelChange {
    Create { name: String, color: String },
    Edit(Label),
    Remove(i64),
}

/// What the server could not tell is missing.
pub async fn fetch_arrangement(http: &HttpClient, session: &AuthorizedSession) -> Arrangement {
    let (pinned, muted, labels, marked, hidden, lifetimes, aside) = tokio::join!(
        pinned(http, session),
        muted(http, session),
        labels(http, session),
        marked(http, session),
        hidden(http, session),
        lifetimes(http, session),
        aside(http, session)
    );
    Arrangement {
        pinned: pinned.ok(),
        muted: muted.ok(),
        labels: labels.ok(),
        marked: marked.ok(),
        hidden: hidden.ok(),
        lifetimes: lifetimes.ok(),
        aside: aside.ok(),
    }
}

/// Which conversations matter less, and whether there is a box for them at all.
async fn aside(http: &HttpClient, session: &AuthorizedSession) -> Result<Aside, ServiceError> {
    let nothing = json!({});
    let settings = http.call(
        session,
        Service::Account,
        Method::Get,
        "/api/setting/me",
        Some(&nothing),
    );
    let body = json!({"version": 1, "imei": session.identity.device_id});
    let path = "/api/archivedchat/list";
    let list = http.call(session, Service::Label, Method::Get, path, Some(&body));
    let (settings, list) = tokio::join!(settings, list);
    let entries = list?;
    let entries = entries["items"].as_array().into_iter().flatten();
    let conversations = entries.filter_map(|entry| {
        let kind = match number(&entry["type"]) {
            Some(1) => ConversationKind::Group,
            _ => ConversationKind::Direct,
        };
        crate::id(kind, &entry["id"])
    });
    Ok(Aside {
        on: number(&settings?["archived_chat_status"]) == Some(1),
        conversations: conversations.collect(),
    })
}

/// Returns how it is afterwards.
pub async fn set_aside(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: &ConversationId,
    is_aside: bool,
    now_ms: i64,
) -> Result<Aside, ErrorCode> {
    let entry = json!({
        "id": id.remote_id, "type": i32::from(id.kind == ConversationKind::Group),
    });
    let body = json!({
        "actionType": i32::from(!is_aside), "ids": [entry], "version": now_ms,
        "imei": session.identity.device_id,
    });
    let path = "/api/archivedchat/update";
    http.call(session, Service::Label, Method::Post, path, Some(&body))
        .await?;
    Ok(aside(http, session).await?)
}

/// Whether there are two boxes, on all devices. Returns how it is afterwards.
pub async fn set_two_boxes(
    http: &HttpClient,
    session: &AuthorizedSession,
    on: bool,
) -> Result<Aside, ErrorCode> {
    let body = json!({"archivedChatStatus": i32::from(on)});
    let path = "/api/setting/update";
    http.call(session, Service::Account, Method::Get, path, Some(&body))
        .await?;
    Ok(aside(http, session).await?)
}

/// Returns everything that is pinned afterwards.
pub async fn set_pinned(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: &ConversationId,
    pinned: bool,
) -> Result<Vec<ConversationId>, ErrorCode> {
    let body = json!({"actionType": if pinned { 1 } else { 2 }, "conversations": [prefixed(id)]});
    let path = "/api/pinconvers/updatev2";
    http.call(
        session,
        Service::Conversation,
        Method::Post,
        path,
        Some(&body),
    )
    .await?;
    Ok(self::pinned(http, session).await?)
}

/// For so many seconds, for ever if negative, or no longer if 0. Returns everything that is
/// silent afterwards, with the time in ms at which that ends.
pub async fn mute(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: &ConversationId,
    seconds: i64,
    now_ms: i64,
) -> Result<Vec<(ConversationId, i64)>, ErrorCode> {
    let body = json!({
        "toid": id.remote_id,
        "duration": if seconds == 0 { -1 } else { seconds.max(-1) },
        "action": if seconds == 0 { 3 } else { 1 },
        "startTime": now_ms / 1000,
        "muteType": if id.kind == ConversationKind::Group { 2 } else { 1 },
        "imei": session.identity.device_id,
    });
    let path = "/api/social/profile/setmute";
    http.call(session, Service::Profile, Method::Post, path, Some(&body))
        .await?;
    Ok(muted(http, session).await?)
}

/// A conversation has one label at most. The server only takes all labels at once, so they are
/// read right before, and whatever we do not understand about them goes back as it came.
pub async fn set_label(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: &ConversationId,
    label: Option<i64>,
) -> Result<Vec<(Label, Vec<ConversationId>)>, ErrorCode> {
    let data = label_data(http, session).await?;
    let mut list = entries(&data);
    let name = prefixed(id);
    for entry in &mut list {
        let wanted = label.is_some() && number(&entry["id"]) == label;
        if !entry["conversations"].is_array() {
            entry["conversations"] = json!([]);
        }
        if let Some(members) = entry["conversations"].as_array_mut() {
            members.retain(|member| *member != json!(name));
            if wanted {
                members.push(json!(name));
            }
        }
    }
    if let Some(label) = label
        && !list.iter().any(|entry| number(&entry["id"]) == Some(label))
    {
        return Err(ErrorCode::NotFound);
    }
    write_labels(http, session, &data, list).await
}

/// See [`set_label`]. Conversations keep a label that is renamed and lose one that is removed.
pub async fn change_label(
    http: &HttpClient,
    session: &AuthorizedSession,
    change: LabelChange,
    now_ms: i64,
) -> Result<Vec<(Label, Vec<ConversationId>)>, ErrorCode> {
    let data = label_data(http, session).await?;
    let mut list = entries(&data);
    let is_it = |entry: &Value, id: i64| number(&entry["id"]) == Some(id);
    match change {
        LabelChange::Create { name, color } => {
            let after = |field: &str| {
                let numbers = list.iter().filter_map(|entry| number(&entry[field]));
                numbers.max().unwrap_or(0) + 1
            };
            list.push(json!({
                "id": after("id"), "text": name, "textKey": "", "conversations": [], "color": color,
                "offset": after("offset"), "emoji": "", "createTime": now_ms,
            }));
        }
        LabelChange::Edit(label) => {
            let entry = list.iter_mut().find(|entry| is_it(entry, label.id));
            let entry = entry.ok_or(ErrorCode::NotFound)?;
            // The key stands for a name that the service translates.
            if entry["text"] != label.name.as_str() {
                entry["textKey"] = json!("");
            }
            entry["text"] = json!(label.name);
            entry["color"] = json!(label.color);
        }
        LabelChange::Remove(id) => list.retain(|entry| !is_it(entry, id)),
    }
    write_labels(http, session, &data, list).await
}

async fn write_labels(
    http: &HttpClient,
    session: &AuthorizedSession,
    before: &Value,
    list: Vec<Value>,
) -> Result<Vec<(Label, Vec<ConversationId>)>, ErrorCode> {
    let labels = read_labels(&list);
    let body = json!({
        "labelData": Value::from(list).to_string(),
        "version": before["version"],
        "imei": session.identity.device_id,
    });
    let path = "/api/convlabel/update";
    http.call(session, Service::Label, Method::Post, path, Some(&body))
        .await?;
    Ok(labels)
}

/// Marks a conversation as unread for all devices, or no longer. Returns all that are marked
/// afterwards. A mark only goes away with a later time than it was made at.
pub async fn set_marked(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: &ConversationId,
    is_marked: bool,
    now_ms: i64,
) -> Result<Vec<ConversationId>, ErrorCode> {
    let (ours, others) = match id.kind {
        ConversationKind::Direct => ("convsUser", "convsGroup"),
        ConversationKind::Group => ("convsGroup", "convsUser"),
    };
    let device = &session.identity.device_id;
    let (path, inner) = if is_marked {
        let entry = json!({"id": id.remote_id, "cliMsgId": now_ms.to_string(), "fromUid": "0", "ts": now_ms});
        (
            "/api/conv/addUnreadMark",
            json!({ours: [entry], others: [], "imei": device}),
        )
    } else {
        let entry = json!({"id": id.remote_id, "ts": now_ms});
        (
            "/api/conv/removeUnreadMark",
            json!({ours: [id.remote_id], others: [], format!("{ours}Data"): [entry],
                format!("{others}Data"): [], "imei": device}),
        )
    };
    let body = json!({"param": inner.to_string()});
    http.call(
        session,
        Service::Conversation,
        Method::Post,
        path,
        Some(&body),
    )
    .await?;
    Ok(marked(http, session).await?)
}

/// Hides a conversation on all devices, or no longer. Returns everything that is hidden afterwards.
pub async fn set_hidden(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: &ConversationId,
    is_hidden: bool,
) -> Result<Hidden, ErrorCode> {
    let is_group = u8::from(id.kind == ConversationKind::Group);
    let this = json!([{"thread_id": id.remote_id, "is_group": is_group}]).to_string();
    let none = "[]".to_owned();
    let (add, remove) = if is_hidden {
        (this, none)
    } else {
        (none, this)
    };
    let body = json!({
        "add_threads": add, "del_threads": remove, "imei": session.identity.device_id,
    });
    let path = "/api/hiddenconvers/add-remove";
    http.call(
        session,
        Service::Conversation,
        Method::Post,
        path,
        Some(&body),
    )
    .await?;
    Ok(hidden(http, session).await?)
}

/// The form in which the server keeps the four digits. `None` if these are not four digits.
pub fn pin_as_kept(digits: &str) -> Option<String> {
    let is_pin = digits.len() == 4 && digits.bytes().all(|byte| byte.is_ascii_digit());
    is_pin.then(|| {
        let sum = Md5::digest(digits.as_bytes());
        sum.iter().map(|byte| format!("{byte:02x}")).collect()
    })
}

/// Chooses the four digits that show hidden conversations, on all devices.
pub async fn set_hidden_pin(
    http: &HttpClient,
    session: &AuthorizedSession,
    digits: &str,
) -> Result<Hidden, ErrorCode> {
    let pin = pin_as_kept(digits).ok_or(ErrorCode::Rejected)?;
    let body = json!({"new_pin": pin, "imei": session.identity.device_id});
    let path = "/api/hiddenconvers/update-pin";
    http.call(
        session,
        Service::Conversation,
        Method::Get,
        path,
        Some(&body),
    )
    .await?;
    Ok(hidden(http, session).await?)
}

/// From now on, messages in the conversation go away for everyone after so many ms, or stay if 0.
/// Returns the lifetimes in all conversations afterwards.
pub async fn set_lifetime(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: &ConversationId,
    lifetime_ms: i64,
) -> Result<Vec<(ConversationId, i64)>, ErrorCode> {
    let body = json!({
        "threadId": id.remote_id, "isGroup": u8::from(id.kind == ConversationKind::Group),
        "ttl": lifetime_ms, "clientLang": "vi",
    });
    let path = "/api/conv/autodelete/updateConvers";
    http.call(
        session,
        Service::Conversation,
        Method::Post,
        path,
        Some(&body),
    )
    .await?;
    Ok(lifetimes(http, session).await?)
}

async fn hidden(http: &HttpClient, session: &AuthorizedSession) -> Result<Hidden, ServiceError> {
    let body = json!({"imei": session.identity.device_id});
    let path = "/api/hiddenconvers/get-all";
    let data = http
        .call(
            session,
            Service::Conversation,
            Method::Get,
            path,
            Some(&body),
        )
        .await?;
    // Taking a list that was not understood for an empty one would show what nobody should see.
    let list = data["threads"].as_array().ok_or(ServiceError::Protocol)?;
    let conversations = list.iter().filter_map(|entry| {
        let kind = kind_of(number(&entry["is_group"]) == Some(1));
        crate::id(kind, &entry["thread_id"])
    });
    Ok(Hidden {
        pin: crate::text(&data["pin"]).unwrap_or_default(),
        conversations: conversations.collect(),
    })
}

async fn lifetimes(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<(ConversationId, i64)>, ServiceError> {
    let path = "/api/conv/autodelete/getConvers";
    let body = json!({});
    let data = http
        .call(
            session,
            Service::Conversation,
            Method::Get,
            path,
            Some(&body),
        )
        .await?;
    let list = data["convers"].as_array().ok_or(ServiceError::Protocol)?;
    let read = list.iter().filter_map(|entry| {
        let kind = kind_of(entry["isGroup"] == true || entry["isGroup"] == 1);
        let lifetime_ms = number(&entry["ttl"]).filter(|ms| *ms > 0)?;
        Some((crate::id(kind, &entry["destId"])?, lifetime_ms))
    });
    Ok(read.collect())
}

fn kind_of(is_group: bool) -> ConversationKind {
    if is_group {
        ConversationKind::Group
    } else {
        ConversationKind::Direct
    }
}

async fn marked(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<ConversationId>, ServiceError> {
    let path = "/api/conv/getUnreadMark";
    let body = json!({});
    let data = http
        .call(
            session,
            Service::Conversation,
            Method::Get,
            path,
            Some(&body),
        )
        .await?;
    let inner = data["data"].as_str().map(serde_json::from_str::<Value>);
    let Some(Ok(lists)) = inner else {
        log::info!("marks: {}", shape(&data));
        return Err(ServiceError::Protocol);
    };
    let kinds = [
        ("convsUser", ConversationKind::Direct),
        ("convsGroup", ConversationKind::Group),
    ];
    let all = kinds.into_iter().flat_map(|(name, kind)| {
        let list = lists[name].as_array().into_iter().flatten();
        list.filter_map(move |entry| crate::id(kind, &entry["id"]))
    });
    Ok(all.collect())
}

async fn pinned(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<ConversationId>, ServiceError> {
    let body = json!({"imei": session.identity.device_id});
    let path = "/api/pinconvers/list";
    let data = http
        .call(
            session,
            Service::Conversation,
            Method::Get,
            path,
            Some(&body),
        )
        .await?;
    Ok(conversations(&data["conversations"]))
}

async fn muted(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<(ConversationId, i64)>, ServiceError> {
    let body = json!({"imei": session.identity.device_id});
    let path = "/api/social/profile/getmute";
    let data = http
        .call(session, Service::Profile, Method::Get, path, Some(&body))
        .await?;
    let lists = [
        ("chatEntries", ConversationKind::Direct),
        ("groupChatEntries", ConversationKind::Group),
    ];
    let entries = lists.into_iter().flat_map(|(name, kind)| {
        let list = data[name].as_array().into_iter().flatten();
        list.map(move |entry| (kind, entry))
    });
    let read = entries.filter_map(|(kind, entry)| {
        let id = crate::id(kind, &entry["id"])?;
        let until = match (number(&entry["duration"])?, number(&entry["startTime"])) {
            (..0, _) => i64::MAX,
            (seconds, start) => start?.saturating_add(seconds).saturating_mul(1000),
        };
        Some((id, until))
    });
    Ok(read.collect())
}

async fn label_data(http: &HttpClient, session: &AuthorizedSession) -> Result<Value, ServiceError> {
    let body = json!({"imei": session.identity.device_id});
    let path = "/api/convlabel/get";
    let data = http
        .call(session, Service::Label, Method::Get, path, Some(&body))
        .await?;
    // Sending back a list that was not understood would erase the labels.
    let whole = data["labelData"]
        .as_str()
        .map(serde_json::from_str::<Vec<Value>>);
    if !matches!(whole, Some(Ok(_))) {
        log::info!("labels: {}", shape(&data));
        return Err(ServiceError::Protocol);
    }
    Ok(data)
}

async fn labels(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<(Label, Vec<ConversationId>)>, ServiceError> {
    Ok(read_labels(&entries(&label_data(http, session).await?)))
}

fn entries(data: &Value) -> Vec<Value> {
    let text = data["labelData"].as_str().unwrap_or_default();
    serde_json::from_str(text).unwrap_or_default()
}

fn read_labels(entries: &[Value]) -> Vec<(Label, Vec<ConversationId>)> {
    let mut labels: Vec<_> = entries
        .iter()
        .filter_map(|entry| {
            let label = Label {
                id: number(&entry["id"])?,
                name: crate::text(&entry["text"])?,
                color: crate::text(&entry["color"]).unwrap_or_default(),
            };
            let place = number(&entry["offset"]).unwrap_or(i64::MAX);
            Some((place, (label, conversations(&entry["conversations"]))))
        })
        .collect();
    labels.sort_by_key(|(place, _)| *place);
    labels.into_iter().map(|(_, label)| label).collect()
}

fn conversations(list: &Value) -> Vec<ConversationId> {
    let list = list.as_array().into_iter().flatten();
    list.filter_map(|name| {
        let (kind, remote_id) = name.as_str()?.split_at_checked(1)?;
        let kind = match kind {
            "u" => ConversationKind::Direct,
            "g" => ConversationKind::Group,
            _ => return None,
        };
        crate::id(kind, &json!(remote_id))
    })
    .collect()
}

fn prefixed(id: &ConversationId) -> String {
    let kind = match id.kind {
        ConversationKind::Direct => 'u',
        ConversationKind::Group => 'g',
    };
    format!("{kind}{}", id.remote_id)
}

fn number(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_str()?.parse().ok())
}
