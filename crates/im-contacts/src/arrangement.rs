//! How the user has arranged the conversations: pinned, silenced, labelled. See
//! `contract/http/{conversation,profile,label}`.

use im_model::{ConversationId, ConversationKind, ErrorCode, Label};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError, shape};
use serde_json::{Value, json};

/// What the server could not tell is missing.
#[derive(Debug, Default, PartialEq)]
pub struct Arrangement {
    /// The first one belongs at the top.
    pub pinned: Option<Vec<ConversationId>>,
    pub muted: Option<Vec<(ConversationId, i64)>>,
    pub labels: Option<Vec<(Label, Vec<ConversationId>)>>,
    /// Those that the user has marked as unread.
    pub marked: Option<Vec<ConversationId>>,
}

/// Something about a label itself. Colours are written as `#rrggbb`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LabelChange {
    Create { name: String, color: String },
    Edit(Label),
    Remove(i64),
}

pub async fn fetch_arrangement(http: &HttpClient, session: &AuthorizedSession) -> Arrangement {
    let (pinned, muted, labels, marked) = tokio::join!(
        pinned(http, session),
        muted(http, session),
        labels(http, session),
        marked(http, session)
    );
    Arrangement {
        pinned: pinned.ok(),
        muted: muted.ok(),
        labels: labels.ok(),
        marked: marked.ok(),
    }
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
