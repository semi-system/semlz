//! What others see of us. See `contract/http/profile`.

use im_model::{ErrorCode, Gender, Person};
use im_transport::{AuthorizedSession, HttpClient, Method, Service, ServiceError};
use serde_json::{Value, json};

use crate::people::read_person;

const LONGEST_NAME: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnChange {
    /// These only go together. The birthday is written like `01/02/1990`.
    Who {
        name: String,
        birthday: String,
        gender: Gender,
    },
    /// A few words, or none.
    About(String),
    /// A square JPEG with sides of this many pixels.
    Picture(Vec<u8>, u32),
}

async fn read_me(http: &HttpClient, session: &AuthorizedSession) -> Result<Value, ServiceError> {
    let body = json!({"imei": session.identity.device_id});
    let path = "/api/social/profile/me-v2";
    let mut data = http
        .call(session, Service::Profile, Method::Get, path, Some(&body))
        .await?;
    Ok(data["profile"].take())
}

pub async fn me(http: &HttpClient, session: &AuthorizedSession) -> Result<Person, ErrorCode> {
    read_person(&read_me(http, session).await?).ok_or(ErrorCode::Internal)
}

/// `number` is one that this account has not used yet.
pub async fn change_me(
    http: &HttpClient,
    session: &AuthorizedSession,
    number: u64,
    change: &OwnChange,
) -> Result<(), ErrorCode> {
    match change {
        OwnChange::Who {
            name,
            birthday,
            gender,
        } => {
            let name = name.trim();
            if !(1..=LONGEST_NAME).contains(&name.chars().count()) {
                return Err(ErrorCode::Rejected);
            }
            let birthday = year_first(birthday).ok_or(ErrorCode::Rejected)?;
            // A business has to say again what it does, or the server forgets it.
            let now = read_me(http, session).await?;
            if now["bizPkg"]["pkgId"].as_i64().unwrap_or(0) != 0 {
                return Err(ErrorCode::Rejected);
            }
            let gender = u8::from(*gender == Gender::Female);
            let profile = json!({"name": name, "dob": birthday, "gender": gender});
            let body = json!({"profile": profile.to_string(), "biz": "{}", "language": "vi"});
            let path = "/api/social/profile/update";
            http.call(session, Service::Profile, Method::Post, path, Some(&body))
                .await?;
        }
        OwnChange::About(words) => {
            let body = json!({"status": words.trim()});
            let path = "/api/social/profile/status";
            http.call(session, Service::Profile, Method::Post, path, Some(&body))
                .await?;
        }
        OwnChange::Picture(picture, side) => {
            let size = json!({"width": side, "height": side});
            let mut processed = size.clone();
            processed["size"] = json!(picture.len());
            let params = json!({
                "avatarSize": 120, "clientId": number.to_string(), "language": "vi",
                "metaData": json!({"origin": size, "processed": processed}).to_string(),
            });
            let path = "/api/profile/upavatar";
            let picture = picture.clone().into();
            http.upload(session, path, None, &params, "blob", picture)
                .await?;
        }
    }
    Ok(())
}

/// Turns `01/02/1990` into `1990-02-01`, if there is such a day.
fn year_first(date: &str) -> Option<String> {
    let number = |text: &str, length: usize| {
        let is_plain = text.len() <= length && text.bytes().all(|byte| byte.is_ascii_digit());
        is_plain.then(|| text.parse::<u32>().ok()).flatten()
    };
    let mut parts = date.trim().split('/');
    let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
    let (day, month, year) = (number(day, 2)?, number(month, 2)?, number(year, 4)?);
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + u32::from(is_leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    let is_date = parts.next().is_none() && (1..=days).contains(&day) && year >= 1900;
    is_date.then(|| format!("{year}-{month:02}-{day:02}"))
}
