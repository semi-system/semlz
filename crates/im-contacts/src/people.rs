//! Finding people, and becoming friends. See `contract/http/friend`.

use im_model::{ErrorCode, FriendRequest, FriendRequests, Gender, Person, Suggestion, clean_name};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError, shape};
use serde_json::{Value, json};

/// The number belongs to nobody, or to someone who does not want to be found by it.
const NOBODY: [i64; 2] = [216, 219];
const AVATAR_SIZE: u32 = 240;
/// Entries of the suggestions that are requests.
const RECEIVED: i64 = 2;

/// What to do about a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FriendAct {
    /// With a few words to them.
    Ask(String),
    /// Takes back our request.
    TakeBack,
    Accept,
    Reject,
    /// Not to be suggested again. With what came with the [`Suggestion`].
    Dismiss {
        source: i64,
        kind: i64,
    },
    Remove,
    Block,
    Unblock,
    /// The same for official accounts.
    BlockOfficial,
    UnblockOfficial,
    /// Gives them a name that only we see, or takes it away if it is empty.
    Rename(String),
}

/// `None` if nobody can be found by it. The server counts these questions, so only ask for whole
/// numbers.
pub async fn find_by_phone(
    http: &HttpClient,
    session: &AuthorizedSession,
    phone: &str,
) -> Result<Option<Person>, ErrorCode> {
    let phone = international(phone).ok_or(ErrorCode::Rejected)?;
    let body = json!({
        "phone": phone, "avatar_size": AVATAR_SIZE, "language": "vi", "imei": session.identity.device_id,
        "reqSrc": 40,
    });
    let path = "/api/friend/profile/get";
    let found = http.call(session, Service::Friend, Method::Get, path, Some(&body));
    match found.await {
        Ok(data) => Ok(read_person(&data)),
        Err(ServiceError::Refused { code, .. }) if NOBODY.contains(&code) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// As the server wants it: digits only, with the country. A leading 0 stands for Vietnam.
fn international(phone: &str) -> Option<String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    let whole = match digits.strip_prefix('0') {
        Some(rest) if !phone.trim_start().starts_with('+') => format!("84{rest}"),
        _ => digits,
    };
    (9..=15).contains(&whole.len()).then_some(whole)
}

pub async fn profile(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: &str,
) -> Result<Person, ErrorCode> {
    let body = json!({
        "phonebook_version": 0, "friend_pversion_map": [format!("{id}_0")], "avatar_size": AVATAR_SIZE,
        "language": "vi", "show_online_status": 1, "imei": session.identity.device_id,
    });
    let path = "/api/social/friend/getprofiles/v2";
    let data = http
        .call(session, Service::Profile, Method::Post, path, Some(&body))
        .await?;
    read_person(&data["changed_profiles"][id]).ok_or(ErrorCode::NotFound)
}

/// People who are no friends, as far as they can be had, and the ids of those who could not be asked about because there
/// is no connection. Friends are known already.
pub async fn strangers(
    http: &HttpClient,
    session: &AuthorizedSession,
    people: &[String],
) -> (Vec<Person>, Vec<String>) {
    const TOGETHER: usize = 50;
    let (mut all, mut unasked) = (Vec::new(), Vec::new());
    for some in people.chunks(TOGETHER) {
        let versions: Vec<_> = some.iter().map(|id| format!("{id}_0")).collect();
        let body = json!({
            "phonebook_version": 0, "friend_pversion_map": versions, "avatar_size": AVATAR_SIZE,
            "language": "vi", "show_online_status": 1, "imei": session.identity.device_id,
        });
        let path = "/api/social/friend/getprofiles/v2";
        let answer = http.call(session, Service::Profile, Method::Post, path, Some(&body));
        let data = match answer.await.map_err(ErrorCode::from) {
            Ok(data) => data,
            Err(ErrorCode::Network | ErrorCode::Timeout) => {
                unasked.extend_from_slice(some);
                continue;
            }
            Err(_) => continue,
        };
        let found = some.iter();
        all.extend(found.filter_map(|id| {
            let person = read_person(&data["changed_profiles"][id])?;
            Some(Person {
                id: id.clone(),
                ..person
            })
        }));
    }
    (all, unasked)
}

/// The address of someone's picture as large as there is, or empty. It is extra as well.
pub async fn large_avatar(http: &HttpClient, session: &AuthorizedSession, id: &str) -> String {
    let body = json!({"fid": id, "imei": session.identity.device_id});
    let path = "/api/social/profile/avatar";
    let answer = http.call(session, Service::Profile, Method::Get, path, Some(&body));
    let data = answer.await.unwrap_or_default();
    let address = ["full_avatar", "bk_full_avatar"].iter();
    let mut address = address.filter_map(|name| crate::text(&data[*name]));
    let address = address.next().unwrap_or_default();
    if !address.is_empty() && !address.starts_with("http") {
        log::info!("the large picture has no address that can be opened");
        return String::new();
    }
    address
}

/// The ids of groups that someone is in as well. They are extra, so failing to get them does no harm.
pub async fn groups_with(http: &HttpClient, session: &AuthorizedSession, id: &str) -> Vec<String> {
    let body = json!({
        "friend_ids": json!([id]).to_string(), "imei": session.identity.device_id,
    });
    let path = "/api/friend/group/related";
    let answer = http.call(session, Service::Friend, Method::Post, path, Some(&body));
    let data = answer.await.unwrap_or_default();
    let groups = data["groupRelateds"][id].as_array().into_iter().flatten();
    groups.filter_map(crate::text).collect()
}

/// Both kinds. If one of them cannot be had, it is empty.
pub async fn requests(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<FriendRequests, ErrorCode> {
    let body = json!({"imei": session.identity.device_id});
    let ask = |path| http.call(session, Service::Friend, Method::Get, path, Some(&body));
    let (received, sent) = tokio::join!(
        ask("/api/friend/recommendsv2/list"),
        ask("/api/friend/requested/list")
    );
    let (data, sent) = match (received, sent) {
        (Err(error), Err(_)) => return Err(error.into()),
        (received, sent) => (received.unwrap_or_default(), sent.unwrap_or_default()),
    };
    let received = received_items(&data).filter_map(|item| {
        let about = &item["dataInfo"];
        let person = (about["recommType"].as_i64()? == RECEIVED).then(|| read_person(about))??;
        let message = crate::text(&about["recommInfo"]["message"]).unwrap_or_default();
        Some(FriendRequest { person, message })
    });
    let received: Vec<_> = received.collect();
    let list = received_items(&data).filter(|item| item["recommItemType"] == 1);
    let suggested = list.filter_map(|item| {
        let about = &item["dataInfo"];
        let kind = about["recommType"]
            .as_i64()
            .filter(|kind| *kind != RECEIVED)?;
        let person = read_person(about)?;
        (!person.is_friend && !person.is_blocked).then(|| Suggestion {
            person,
            source: about["recommSrc"].as_i64().unwrap_or(-1),
            kind,
        })
    });
    let suggested = suggested.collect();
    let list = sent.as_object().into_iter().flatten();
    let mut sent: Vec<_> = list
        .filter_map(|(_, about)| {
            let time = about["fReqInfo"]["time"].as_i64().unwrap_or(0);
            let message = crate::text(&about["fReqInfo"]["message"]).unwrap_or_default();
            let person = read_person(about)?;
            Some((time, FriendRequest { person, message }))
        })
        .collect();
    // The latest first. Many have no time, and stay in the order of their names.
    sent.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.person.name.cmp(&y.person.name)));
    let sent = sent.into_iter().map(|(_, request)| request).collect();
    Ok(FriendRequests {
        received,
        sent,
        suggested,
    })
}

fn received_items(data: &Value) -> impl Iterator<Item = &Value> {
    data["recommItems"].as_array().into_iter().flatten()
}

pub async fn act(
    http: &HttpClient,
    session: &AuthorizedSession,
    id: &str,
    act: &FriendAct,
) -> Result<(), ErrorCode> {
    let device = &session.identity.device_id;
    let plain = json!({"fid": id, "imei": device});
    let (service, method, path, body) = match act {
        FriendAct::Ask(message) => {
            let source = json!({"uidTo": id}).to_string();
            let body = json!({
                "toid": id, "msg": message, "reqsrc": 30, "imei": device, "language": "vi", "srcParams": source,
            });
            (Service::Friend, Method::Post, "/api/friend/sendreq", body)
        }
        FriendAct::Accept => {
            let body = json!({"fid": id, "language": "vi"});
            (Service::Friend, Method::Post, "/api/friend/accept", body)
        }
        FriendAct::Reject => {
            let body = json!({"fid": id});
            (Service::Friend, Method::Post, "/api/friend/reject", body)
        }
        FriendAct::Dismiss { source, kind } => {
            let body = json!({"uid": id, "src": source, "type": kind});
            let path = "/api/friend/recommendsv2/remove";
            (Service::Friend, Method::Post, path, body)
        }
        FriendAct::TakeBack => {
            let body = json!({"fid": id});
            (Service::Friend, Method::Post, "/api/friend/undo", body)
        }
        FriendAct::Remove => (Service::Friend, Method::Post, "/api/friend/remove", plain),
        FriendAct::Block => (Service::Friend, Method::Post, "/api/friend/block", plain),
        FriendAct::Unblock => (Service::Friend, Method::Post, "/api/friend/unblock", plain),
        FriendAct::BlockOfficial => {
            let body = json!({"oaid": id});
            (Service::Profile, Method::Post, "/api/social/oa/block", body)
        }
        FriendAct::UnblockOfficial => {
            let body = json!({"oaid": id});
            (
                Service::Profile,
                Method::Post,
                "/api/social/oa/unblock",
                body,
            )
        }
        FriendAct::Rename(name) if name.trim().is_empty() => {
            let body = json!({"friendId": id});
            (Service::Alias, Method::Get, "/api/alias/remove", body)
        }
        FriendAct::Rename(name) => {
            let body = json!({"friendId": id, "alias": name.trim(), "imei": device});
            (Service::Alias, Method::Get, "/api/alias/update", body)
        }
    };
    http.call(session, service, method, path, Some(&body))
        .await?;
    Ok(())
}

/// The names we gave to friends. They are extra, so failing to get them does no harm.
pub(crate) async fn aliases(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Vec<(String, String)> {
    const PER_PAGE: usize = 500;
    let mut names = Vec::new();
    for page in 1..=20 {
        let body = json!({"page": page, "count": PER_PAGE, "imei": session.identity.device_id});
        let path = "/api/alias/list";
        let answer = http.call(session, Service::Alias, Method::Get, path, Some(&body));
        let Ok(data) = answer.await else { break };
        let list = data["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        names.extend(list.iter().filter_map(|item| {
            let id = crate::id(im_model::ConversationKind::Direct, &item["userId"])?;
            Some((id.remote_id, clean_name(item["alias"].as_str()?)))
        }));
        if list.len() < PER_PAGE {
            log::info!(
                "own names for friends: {} on page {page}, {}",
                names.len(),
                shape(&data)
            );
            break;
        }
    }
    names.retain(|(_, name)| !name.is_empty());
    names
}

/// The service writes the same things in two ways.
pub(crate) fn read_person(value: &Value) -> Option<Person> {
    let text = |names: [&str; 2]| names.iter().find_map(|name| crate::text(&value[*name]));
    let id = ["userId", "uid"].iter().find_map(|name| {
        crate::id(im_model::ConversationKind::Direct, &value[*name]).map(|id| id.remote_id)
    })?;
    let own_name = clean_name(&text(["zaloName", "zalo_name"]).unwrap_or_default());
    let name = clean_name(&text(["displayName", "display_name"]).unwrap_or_default());
    let is = |name: &str| value[name].as_i64() == Some(1) || value[name] == true;
    let is_official = value["type"].as_i64().is_some_and(|kind| kind >= 1);
    Some(Person {
        id,
        name: if name.is_empty() {
            own_name.clone()
        } else {
            name
        },
        own_name,
        avatar: crate::text(&value["avatar"]).unwrap_or_default(),
        large_avatar: String::new(),
        about: crate::text(&value["status"]).unwrap_or_default(),
        // Official accounts have these fields as well, with something in them that means nothing.
        birthday: crate::text(&value["sdob"])
            .filter(|_| !is_official)
            .unwrap_or_default(),
        gender: match value["gender"].as_i64() {
            _ if is_official => Gender::Unknown,
            Some(0) => Gender::Male,
            Some(1) => Gender::Female,
            _ => Gender::Unknown,
        },
        cover: crate::text(&value["cover"]).unwrap_or_default(),
        phone: text(["phoneNumber", "phone_number"]).unwrap_or_default(),
        groups: Vec::new(),
        is_friend: is("isFr"),
        is_blocked: is("isBlocked"),
        is_official,
    })
}

#[cfg(test)]
mod tests {
    use super::international;

    #[test]
    fn numbers_are_written_with_their_country() {
        let whole = |phone| international(phone).unwrap_or_default();
        assert_eq!(whole("0912 345 678"), "84912345678");
        assert_eq!(whole("+84 912.345.678"), "84912345678");
        assert_eq!(whole("+1 (212) 555-0100"), "12125550100");
        assert_eq!(whole("84912345678"), "84912345678");
        assert_eq!([whole("0912"), whole("abc"), whole("")], ["", "", ""]);
    }
}
