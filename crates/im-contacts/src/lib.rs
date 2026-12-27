//! Names of people and groups. For now only what the lists need.

use im_model::{Contact, ConversationId, ConversationKind, ErrorCode};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError, shape};
use serde_json::{Map, Value, json};

const GROUPS_PER_REQUEST: usize = 50;
/// The conversation with oneself.
const NOTES: &str = "Tài liệu của tôi";

/// Everyone with a name. If only friends or only groups can be had, returns those.
pub async fn fetch_directory(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<Contact>, ErrorCode> {
    let friends = friends(http, session).await.map_err(ErrorCode::from);
    let groups = groups(http, session).await.map_err(ErrorCode::from);
    match (friends, groups) {
        (Err(ErrorCode::SessionExpired), _) | (_, Err(ErrorCode::SessionExpired)) => {
            Err(ErrorCode::SessionExpired)
        }
        (Err(error), Err(_)) => Err(error),
        (friends, groups) => {
            let mut named: Vec<_> = [friends, groups].into_iter().flatten().flatten().collect();
            // The service lists the place for one's own notes under changing names, or not at all.
            if let Some(notes) = &session.notes_id {
                named.retain(|contact| contact.id.remote_id != *notes);
                let id = ConversationId {
                    kind: ConversationKind::Direct,
                    remote_id: notes.clone(),
                };
                named.push(Contact {
                    id,
                    name: NOTES.into(),
                    avatar: String::new(),
                });
            }
            Ok(named)
        }
    }
}

async fn friends(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<Contact>, ServiceError> {
    let body = json!({
        "incInvalid": 1, "page": 1, "count": 20000, "avatar_size": 160, "actiontime": 0,
        "imei": session.identity.device_id,
    });
    let path = "/api/social/friend/getfriends";
    let data = http
        .call(session, Service::Profile, Method::Get, path, Some(&body))
        .await?;
    let list = data.as_array().or_else(|| data["friends"].as_array());
    let named = list.into_iter().flatten().filter_map(|friend| {
        let name = ["displayName", "zaloName"]
            .iter()
            .find_map(|key| text(&friend[key]))?;
        Some(Contact {
            id: id(ConversationKind::Direct, &friend["userId"])?,
            name,
            avatar: text(&friend["avatar"]).unwrap_or_default(),
        })
    });
    let named: Vec<_> = named.collect();
    log::info!("friends: {}, {} with names", shape(&data), named.len());
    Ok(named)
}

async fn groups(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<Contact>, ServiceError> {
    let list = http
        .call(
            session,
            Service::Group,
            Method::Get,
            "/api/group/getlg/v4",
            None,
        )
        .await?;
    let ids: Vec<_> = list["gridVerMap"]
        .as_object()
        .into_iter()
        .flat_map(Map::keys)
        .collect();
    log::info!("groups: {}, {} ids", shape(&list), ids.len());
    let mut named = Vec::new();
    for portion in ids.chunks(GROUPS_PER_REQUEST) {
        // Claiming to know version 0 of every group makes the server send them all.
        let versions: Map<_, _> = portion.iter().map(|id| ((*id).clone(), json!(0))).collect();
        let body = json!({
            "gridVerMap": Value::Object(versions).to_string(),
            "imei": session.identity.device_id,
        });
        let path = "/api/group/getmg-v2";
        let data = http
            .call(session, Service::Group, Method::Post, path, Some(&body))
            .await?;
        let left = data["removedsGroup"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        for (group, info) in data["gridInfoMap"].as_object().into_iter().flatten() {
            let group = json!(group);
            if let (false, Some(name)) = (left.contains(&group), text(&info["name"])) {
                named.extend(id(ConversationKind::Group, &group).map(|id| Contact {
                    id,
                    name,
                    avatar: text(&info["avt"]).unwrap_or_default(),
                }));
            }
        }
    }
    Ok(named)
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn id(kind: ConversationKind, value: &Value) -> Option<ConversationId> {
    let remote_id = match value {
        Value::Number(number) => number.to_string(),
        value => text(value)?,
    };
    (remote_id != "0").then_some(ConversationId { kind, remote_id })
}
