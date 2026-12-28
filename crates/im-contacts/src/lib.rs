//! Names of people and groups, and how the user has arranged the conversations with them.

mod arrangement;
mod groups;
mod own;
mod people;

use std::collections::HashMap;

use im_model::{Contact, ConversationId, ConversationKind, ErrorCode, OWN_NOTES, clean_name};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError, shape};
use serde_json::{Map, Value, json};

pub use arrangement::{
    LabelChange, change_label, fetch_arrangement, mute, pin_as_kept, set_aside, set_hidden,
    set_hidden_pin, set_label, set_lifetime, set_marked, set_pinned, set_two_boxes,
};

pub use groups::{
    GroupAct, accept as accept_invitation, act as group_act, create as create_group,
    decline as decline_invitation, invitations, join, load_group, look_at_link,
};
pub use own::{OwnChange, OwnPicture, change_me, me, my_pictures};
pub use people::{
    FriendAct, act as befriend, find_by_phone, groups_with, large_avatar, profile,
    requests as friend_requests, strangers,
};

const GROUPS_PER_REQUEST: usize = 50;

/// Everyone with a name. A half that could not be had is missing, which is not the same as empty.
#[derive(Debug, Default, PartialEq)]
pub struct Directory {
    /// With the place for one's own notes.
    pub friends: Option<Vec<Contact>>,
    pub groups: Option<Vec<Contact>>,
}

/// Fails if both halves do, or if the session has ended.
pub async fn fetch_directory(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Directory, ErrorCode> {
    let (friends, names, groups) = tokio::join!(
        friends(http, session),
        people::aliases(http, session),
        groups(http, session)
    );
    let groups = groups.map_err(ErrorCode::from);
    let friends = friends.map_err(ErrorCode::from).map(|mut friends| {
        let names: HashMap<_, _> = names.into_iter().collect();
        for friend in &mut friends {
            if let Some(name) = names.get(&friend.id.remote_id) {
                friend.name.clone_from(name);
            }
        }
        // The service lists the place for one's own notes under changing names, or not at all.
        if let Some(notes) = &session.notes_id {
            friends.retain(|contact| contact.id.remote_id != *notes);
            friends.push(Contact {
                id: ConversationId {
                    kind: ConversationKind::Direct,
                    remote_id: notes.clone(),
                },
                name: OWN_NOTES.into(),
                avatar: String::new(),
            });
        }
        friends
    });
    match (friends, groups) {
        (Err(ErrorCode::SessionExpired), _) | (_, Err(ErrorCode::SessionExpired)) => {
            Err(ErrorCode::SessionExpired)
        }
        (Err(error), Err(_)) => Err(error),
        (friends, groups) => Ok(Directory {
            friends: friends.ok(),
            groups: groups.ok(),
        }),
    }
}

async fn friends(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<Contact>, ServiceError> {
    let data = friend_list(http, session).await?;
    let named = entries(&data).filter_map(read_friend);
    let named: Vec<_> = named.collect();
    log::info!("friends: {}, {} with names", shape(&data), named.len());
    Ok(named)
}

async fn friend_list(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Value, ServiceError> {
    let body = json!({
        "incInvalid": 1, "page": 1, "count": 20000, "avatar_size": 160, "actiontime": 0,
        "imei": session.identity.device_id,
    });
    let path = "/api/social/friend/getfriends";
    http.call(session, Service::Profile, Method::Get, path, Some(&body))
        .await
}

/// When friends were here last, in ms. Those who were not for long, or do not tell, are left out.
pub async fn last_seen(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<(String, i64)>, ErrorCode> {
    let data = friend_list(http, session).await?;
    let seen = entries(&data).filter_map(|friend| {
        let when = friend["lastActionTime"].as_i64().filter(|when| *when > 0)?;
        Some((
            id(ConversationKind::Direct, &friend["userId"])?.remote_id,
            when,
        ))
    });
    Ok(seen.collect())
}

/// Friends whose messages we have refused. The service does not tell of others.
pub async fn blocked(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<Contact>, ErrorCode> {
    let data = friend_list(http, session).await?;
    let blocked = entries(&data).filter(|friend| friend["isBlocked"] == 1);
    Ok(blocked.filter_map(read_friend).collect())
}

fn entries(data: &Value) -> impl Iterator<Item = &Value> {
    let list = data.as_array().or_else(|| data["friends"].as_array());
    list.into_iter().flatten()
}

fn read_friend(friend: &Value) -> Option<Contact> {
    let name = ["displayName", "zaloName"]
        .iter()
        .find_map(|key| name(&friend[key]))?;
    Some(Contact {
        id: id(ConversationKind::Direct, &friend["userId"])?,
        name,
        avatar: text(&friend["avatar"]).unwrap_or_default(),
    })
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
            if let (false, Some(name)) = (left.contains(&group), name(&info["name"])) {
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

fn name(value: &Value) -> Option<String> {
    let name = clean_name(value.as_str()?);
    (!name.is_empty()).then_some(name)
}

fn id(kind: ConversationKind, value: &Value) -> Option<ConversationId> {
    let remote_id = match value {
        Value::Number(number) => number.to_string(),
        value => text(value)?,
    };
    (remote_id != "0").then_some(ConversationId { kind, remote_id })
}

/// The address of the code that leads to a person, for their contact card. Empty if there is none.
pub async fn code_of(
    http: &HttpClient,
    session: &AuthorizedSession,
    person: &str,
) -> Result<String, ErrorCode> {
    let body = json!({"fids": [person]});
    let path = "/api/friend/mget-qr";
    let codes = http
        .call(session, Service::Friend, Method::Post, path, Some(&body))
        .await?;
    Ok(text(&codes[person]).unwrap_or_default())
}

/// Everyone in a group that the server tells `about`, with the names under which they are known to us.
async fn members(
    http: &HttpClient,
    session: &AuthorizedSession,
    about: &Value,
) -> Result<Vec<Contact>, ErrorCode> {
    // Entries are "<user>_<version of the profile>".
    let entries = about["memVerList"].as_array();
    let users: Vec<_> = entries
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.as_str()?.split('_').next())
        .filter(|user| !user.is_empty())
        .collect();
    let mut members = Vec::new();
    for portion in users.chunks(GROUPS_PER_REQUEST) {
        let versions: Vec<_> = portion.iter().map(|user| format!("{user}_0")).collect();
        let body = json!({"friend_pversion_map": versions});
        let path = "/api/social/group/members";
        let data = http
            .call(session, Service::Profile, Method::Post, path, Some(&body))
            .await?;
        for user in portion {
            let profile = &data["profiles"][*user];
            let names = ["displayName", "zaloName"];
            let name = names.iter().find_map(|key| name(&profile[key]));
            members.extend(name.map(|name| Contact {
                id: ConversationId {
                    kind: ConversationKind::Direct,
                    remote_id: (*user).to_owned(),
                },
                name,
                avatar: text(&profile["avatar"]).unwrap_or_default(),
            }));
        }
    }
    Ok(members)
}

/// The same for a group of which only the id is known.
pub async fn fetch_members(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
) -> Result<Vec<Contact>, ErrorCode> {
    members(http, session, &groups::fetch(http, session, group).await?).await
}
