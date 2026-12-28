//! What a group is like, and what can be done in it. See `contract/http/group`.

use im_model::{ErrorCode, GroupInfo, GroupSetting, Invitation, Member, Role, clean_name};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError};
use serde_json::{Value, json};

const INFO: &str = "/api/group/getmg-v2";
/// Only addresses that start like this lead to groups.
const LINK: &str = "https://zalo.me/g/";
const NOT_WAITING: i64 = 170;
const ALREADY_THERE: i64 = 178;
const NO_SUCH_LINK: i64 = 227;
const HAS_TO_WAIT: i64 = 240;

/// What to do in a group. The server knows best whether we may.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupAct {
    Add(Vec<String>),
    Remove(String),
    /// Removes them, and nobody can let them in again before `Unblock`.
    Block(String),
    Unblock(String),
    Rename(String),
    /// A JPEG.
    SetPicture(Vec<u8>),
    Promote(String),
    Demote(String),
    /// Makes someone else the owner.
    HandOver(String),
    Leave {
        silently: bool,
    },
    /// Ends the group for everyone.
    Dissolve,
    Set(GroupSetting, bool),
    /// Makes a new link for joining. An older one stops working.
    OpenLink,
    CloseLink,
    /// To someone who wants to join.
    Answer {
        person: String,
        yes: bool,
    },
}

/// The service's name for a setting.
fn field(setting: GroupSetting) -> &'static str {
    match setting {
        GroupSetting::NamesLocked => "blockName",
        GroupSetting::AdminsMarked => "signAdminMsg",
        GroupSetting::PinsLocked => "setTopicOnly",
        GroupSetting::HistoryShared => "enableMsgHistory",
        GroupSetting::JoinApproval => "joinAppr",
        GroupSetting::NotesLocked => "lockCreatePost",
        GroupSetting::PollsLocked => "lockCreatePoll",
        GroupSetting::WritingLocked => "lockSendMsg",
    }
}

/// Everything about a group that we are in.
pub async fn load_group(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
) -> Result<GroupInfo, ErrorCode> {
    let about = fetch(http, session, group).await?;
    let mut info = read_group(group, &about, &session.remote_uid);
    let profiles = crate::members(http, session, &about).await?;
    let known = profiles.into_iter().map(|person| Member {
        role: role_of(&about, &person.id.remote_id),
        id: person.id.remote_id,
        name: person.name,
        avatar: person.avatar,
    });
    info.members = known.collect();
    in_order(&mut info.members);
    let asked = json!({"grid": group, "imei": session.identity.device_id});
    let ask = |path| http.call(session, Service::Group, Method::Get, path, Some(&asked));
    // Both are extra: without them the group can still be shown.
    if let Ok(link) = ask("/api/group/link/detail").await
        && link["enabled"] == 1
    {
        info.link = crate::text(&link["link"]).unwrap_or_default();
    }
    if info.is_managed_by_us()
        && let Ok(waiting) = ask("/api/group/pending-mems/list").await
    {
        let users = waiting["users"].as_array().into_iter().flatten();
        let users = users.filter_map(|user| read_member(user, ["uid", "dpn"]));
        info.waiting = users.collect();
    }
    if info.is_managed_by_us() {
        info.blocked = blocked(http, session, group).await;
    }
    Ok(info)
}

/// As many as the service tells before something goes wrong.
async fn blocked(http: &HttpClient, session: &AuthorizedSession, group: &str) -> Vec<Member> {
    let mut found = Vec::new();
    for page in 1..=20 {
        let body =
            json!({"grid": group, "page": page, "count": 50, "imei": session.identity.device_id});
        let path = "/api/group/blockedmems/list";
        let answer = http.call(session, Service::Group, Method::Get, path, Some(&body));
        let Ok(answer) = answer.await else { break };
        let people = answer["blocked_members"].as_array().into_iter().flatten();
        found.extend(people.filter_map(|one| read_member(one, ["id", "dName"])));
        if answer["has_more"] != 1 {
            break;
        }
    }
    found
}

pub(crate) async fn fetch(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
) -> Result<Value, ErrorCode> {
    let body = json!({
        "gridVerMap": json!({group: 0}).to_string(), "imei": session.identity.device_id,
    });
    let mut data = http
        .call(session, Service::Group, Method::Post, INFO, Some(&body))
        .await?;
    match data["gridInfoMap"][group].take() {
        Value::Null => Err(ErrorCode::NotFound),
        about => Ok(about),
    }
}

fn read_group(id: &str, about: &Value, me: &str) -> GroupInfo {
    let text = |name: &str| crate::text(&about[name]).unwrap_or_default();
    let is_on = |setting: &GroupSetting| about["setting"][field(*setting)] == 1;
    GroupInfo {
        id: id.into(),
        name: clean_name(&text("name")),
        avatar: text("avt"),
        about: text("desc"),
        total: about["totalMember"]
            .as_u64()
            .and_then(|total| total.try_into().ok())
            .unwrap_or(0),
        role: role_of(about, me),
        settings: GroupSetting::ALL.into_iter().filter(is_on).collect(),
        ..GroupInfo::default()
    }
}

fn role_of(about: &Value, person: &str) -> Role {
    let deputies = about["adminIds"].as_array();
    if about["creatorId"] == person {
        Role::Owner
    } else if deputies.is_some_and(|ids| ids.iter().any(|id| id == person)) {
        Role::Deputy
    } else {
        Role::Member
    }
}

fn read_member(user: &Value, [id, name]: [&str; 2]) -> Option<Member> {
    Some(Member {
        id: crate::text(&user[id])?,
        name: clean_name(&crate::text(&user[name]).unwrap_or_default()),
        avatar: crate::text(&user["avatar"]).unwrap_or_default(),
        role: Role::Member,
    })
}

fn in_order(members: &mut [Member]) {
    members.sort_by_cached_key(|member| (member.role as u8, member.name.to_lowercase()));
}

pub async fn act(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
    act: &GroupAct,
) -> Result<(), ErrorCode> {
    let device = &session.identity.device_id;
    let with = |people: &[&str]| json!({"grid": group, "members": people, "imei": device});
    let plain = json!({"grid": group, "imei": device});
    let (method, path, body) = match act {
        GroupAct::Add(people) => {
            let body = json!({
                "grid": group, "members": people, "memberTypes": vec![-1; people.len()], "imei": device,
                "clientLang": "vi",
            });
            (Method::Post, "/api/group/invite/v2", body)
        }
        GroupAct::Remove(person) => (Method::Post, "/api/group/kickout", with(&[person])),
        GroupAct::Block(person) => {
            let body = json!({"grid": group, "members": [person]});
            (Method::Get, "/api/group/blockedmems/add", body)
        }
        GroupAct::Unblock(person) => {
            let body = json!({"grid": group, "members": [person]});
            (Method::Get, "/api/group/blockedmems/remove", body)
        }
        GroupAct::Rename(name) if name.trim().is_empty() => return Err(ErrorCode::Rejected),
        GroupAct::Rename(name) => {
            let body = json!({"grid": group, "gname": name.trim(), "imei": device});
            (Method::Post, "/api/group/updateinfo", body)
        }
        GroupAct::SetPicture(picture) => {
            return set_picture(http, session, group, picture).await;
        }
        GroupAct::Promote(person) => (Method::Get, "/api/group/admins/add", with(&[person])),
        GroupAct::Demote(person) => (Method::Get, "/api/group/admins/remove", with(&[person])),
        GroupAct::HandOver(person) => {
            let body =
                json!({"grid": group, "newAdminId": person, "imei": device, "language": "vi"});
            (Method::Get, "/api/group/change-owner", body)
        }
        GroupAct::Leave { silently } => {
            let body = json!({
                "grids": [group], "imei": device, "silent": u8::from(*silently), "language": "vi",
            });
            (Method::Post, "/api/group/leave", body)
        }
        GroupAct::Dissolve => (Method::Post, "/api/group/disperse", plain),
        GroupAct::Set(setting, on) => {
            // All of them are sent every time, so the others have to be known.
            let now = &fetch(http, session, group).await?["setting"];
            let body = settings_with(now, *setting, *on, group, device);
            (Method::Get, "/api/group/setting/update", body)
        }
        GroupAct::OpenLink => (Method::Get, "/api/group/link/new", plain),
        GroupAct::CloseLink => {
            let body = json!({"grid": group});
            (Method::Get, "/api/group/link/disable", body)
        }
        GroupAct::Answer { person, yes } => {
            let body = json!({"grid": group, "members": [person], "isApprove": u8::from(*yes)});
            (Method::Get, "/api/group/pending-mems/review", body)
        }
    };
    let answer = http
        .call(session, Service::Group, method, path, Some(&body))
        .await?;
    match act {
        GroupAct::Add(people) => all_went_well(&answer, people.len()),
        GroupAct::Remove(_) => all_went_well(&answer, 1),
        GroupAct::Block(person) => {
            // Blocking may have removed them already, which is no failure.
            let body = with(&[person]);
            let path = "/api/group/kickout";
            let gone = http.call(session, Service::Group, Method::Post, path, Some(&body));
            gone.await.map_or_else(
                |error| match error {
                    ServiceError::Refused { .. } => Ok(()),
                    error => Err(error.into()),
                },
                |_| Ok(()),
            )
        }
        GroupAct::Answer { person, .. } => match answer[person].as_i64() {
            // Someone else was faster.
            None | Some(0 | NOT_WAITING | ALREADY_THERE) => Ok(()),
            Some(_) => Err(ErrorCode::Rejected),
        },
        _ => Ok(()),
    }
}

/// The service says yes also if it left out some people, or all of them.
fn all_went_well(answer: &Value, asked: usize) -> Result<(), ErrorCode> {
    match answer["errorMembers"].as_array().map_or(0, Vec::len) {
        0 => Ok(()),
        left_out if left_out < asked => Err(ErrorCode::Partly),
        _ => Err(ErrorCode::Rejected),
    }
}

fn settings_with(now: &Value, changed: GroupSetting, on: bool, group: &str, device: &str) -> Value {
    let mut body = json!({"blocked_members": [], "grid": group, "imei": device});
    // The last ones are only kept as they are.
    let others = ["lockViewMember", "bannFeature", "dirtyMedia", "banDuration"];
    for name in GroupSetting::ALL.map(field).into_iter().chain(others) {
        body[name] = json!(now[name].as_i64().unwrap_or(0));
    }
    body[field(changed)] = json!(u8::from(on));
    body
}

async fn set_picture(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
    picture: &[u8],
) -> Result<(), ErrorCode> {
    let params = json!({
        "grid": group, "avatarSize": 120, "clientId": format!("g{group}{}", picture.len()),
        "imei": session.identity.device_id, "originWidth": 640, "originHeight": 640,
    });
    let path = "/api/group/upavatar";
    http.upload(
        session,
        path,
        None,
        &params,
        "blob",
        picture.to_vec().into(),
    )
    .await?;
    Ok(())
}

/// Returns the id of the new group.
pub async fn create(
    http: &HttpClient,
    session: &AuthorizedSession,
    number: u64,
    name: &str,
    people: &[String],
) -> Result<String, ErrorCode> {
    if people.is_empty() || name.trim().is_empty() {
        return Err(ErrorCode::Rejected);
    }
    let body = json!({
        "clientId": number, "gname": name.trim(), "gdesc": null, "members": people,
        "membersTypes": vec![-1; people.len()], "nameChanged": 1, "createLink": 1, "clientLang": "vi",
        "imei": session.identity.device_id, "zsource": 601,
    });
    let path = "/api/group/create/v2";
    let answer = http
        .call(session, Service::Group, Method::Post, path, Some(&body))
        .await?;
    crate::text(&answer["groupId"]).ok_or(ErrorCode::Rejected)
}

/// What a group is like that someone has sent us a link to. Only some of its members are told.
pub async fn look_at_link(
    http: &HttpClient,
    session: &AuthorizedSession,
    link: &str,
) -> Result<GroupInfo, ErrorCode> {
    let link = checked(link)?;
    let body = json!({"link": link, "avatar_size": 120, "member_avatar_size": 120, "mpage": 1});
    let path = "/api/group/link/ginfo";
    let about = http
        .call(session, Service::Group, Method::Get, path, Some(&body))
        .await
        .map_err(told)?;
    let id = crate::text(&about["groupId"]).ok_or(ErrorCode::NotFound)?;
    let mut info = read_group(&id, &about, &session.remote_uid);
    let members = about["currentMems"].as_array().into_iter().flatten();
    let members = members.filter_map(|user| {
        let member = read_member(user, ["id", "dName"])?;
        Some(Member {
            role: role_of(&about, &member.id),
            ..member
        })
    });
    info.members = members.collect();
    in_order(&mut info.members);
    info.link = link.into();
    Ok(info)
}

/// Into which groups others have invited us.
pub async fn invitations(
    http: &HttpClient,
    session: &AuthorizedSession,
) -> Result<Vec<Invitation>, ErrorCode> {
    let body = json!({
        "mpage": 1, "page": 0, "invPerPage": 50, "mcount": 10, "lastGroupId": null, "avatar_size": 120, "member_avatar_size": 120,
    });
    let path = "/api/group/inv-box/list";
    let answer = http
        .call(session, Service::Group, Method::Get, path, Some(&body))
        .await?;
    let list = answer["invitations"].as_array().into_iter().flatten();
    let list = list.filter_map(|one| {
        let (group, by) = (&one["groupInfo"], &one["inviterInfo"]);
        let text = |value: &Value| crate::text(value).unwrap_or_default();
        let name = Some(text(&by["dName"])).filter(|name| !name.is_empty());
        Some(Invitation {
            group: crate::text(&group["groupId"])?,
            name: clean_name(&text(&group["name"])),
            avatar: text(&group["avt"]),
            by: clean_name(&name.unwrap_or_else(|| text(&by["zaloName"]))),
            waits: one["type"] == 1,
        })
    });
    Ok(list.collect())
}

/// `Waiting` means that someone there has to agree first.
pub async fn accept(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
) -> Result<(), ErrorCode> {
    let body = json!({"grid": group, "lang": "vi"});
    let path = "/api/group/inv-box/join";
    let answer = http.call(session, Service::Group, Method::Get, path, Some(&body));
    joined(answer.await)
}

pub async fn decline(
    http: &HttpClient,
    session: &AuthorizedSession,
    group: &str,
) -> Result<(), ErrorCode> {
    let body = json!({"invitations": json!([{"grid": group}]).to_string(), "block": 0});
    let path = "/api/group/inv-box/mdel-inv";
    http.call(session, Service::Group, Method::Get, path, Some(&body))
        .await?;
    Ok(())
}

/// `Waiting` means that someone there has to agree first.
pub async fn join(
    http: &HttpClient,
    session: &AuthorizedSession,
    link: &str,
) -> Result<(), ErrorCode> {
    let body = json!({"link": checked(link)?, "clientLang": "vi"});
    let path = "/api/group/link/join";
    let answer = http.call(session, Service::Group, Method::Get, path, Some(&body));
    joined(answer.await)
}

fn joined(answer: Result<Value, ServiceError>) -> Result<(), ErrorCode> {
    match answer {
        Ok(_)
        | Err(ServiceError::Refused {
            code: ALREADY_THERE,
            ..
        }) => Ok(()),
        Err(error) => Err(told(error)),
    }
}

fn told(error: ServiceError) -> ErrorCode {
    match error {
        ServiceError::Refused {
            code: HAS_TO_WAIT, ..
        } => ErrorCode::Waiting,
        ServiceError::Refused {
            code: NO_SUCH_LINK, ..
        } => ErrorCode::NotFound,
        error => error.into(),
    }
}

/// Nothing but such links goes to the server.
fn checked(link: &str) -> Result<&str, ErrorCode> {
    let name = link.strip_prefix(LINK).ok_or(ErrorCode::Rejected)?;
    let plain = !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric());
    plain.then_some(link).ok_or(ErrorCode::Rejected)
}
