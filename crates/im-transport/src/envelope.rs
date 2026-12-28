use std::borrow::Cow;
use std::io::Read;

use flate2::read::GzDecoder;
use im_crypto::CryptoError;
use im_model::ErrorCode;
use serde_json::Value;

use crate::{HttpClient, NetError, Reply};

/// Why a request got no usable answer.
#[derive(Clone, Debug, PartialEq)]
pub enum ServiceError {
    Net(NetError),
    Http(u16),
    /// The server understood and said no. `data` may explain.
    Refused {
        code: i64,
        data: Value,
    },
    /// The answer makes no sense to us.
    Protocol,
}

impl From<NetError> for ServiceError {
    fn from(error: NetError) -> Self {
        Self::Net(error)
    }
}

impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Net(error) => error.fmt(f),
            Self::Http(status) => write!(f, "HTTP status {status}"),
            Self::Refused { code, .. } => write!(f, "refused with code {code}"),
            Self::Protocol => f.write_str("unintelligible answer"),
        }
    }
}

impl std::error::Error for ServiceError {}

impl From<ServiceError> for ErrorCode {
    fn from(error: ServiceError) -> Self {
        match error {
            ServiceError::Net(NetError::Offline) | ServiceError::Http(500..) => Self::Network,
            ServiceError::Net(NetError::NoReply) => Self::Timeout,
            // These two codes, and nothing else, mean that the session is over.
            ServiceError::Refused {
                code: 600 | -102, ..
            } => Self::SessionExpired,
            ServiceError::Refused {
                code: 18012 | -69, ..
            }
            | ServiceError::Http(429) => Self::RateLimited,
            ServiceError::Http(404) => Self::NotFound,
            _ => Self::Rejected,
        }
    }
}

/// Unwraps an answer down to its `data`, checking the error code of every layer on the way.
/// `open` decrypts with the key that belongs to the request.
pub fn open_reply(
    reply: &Reply,
    open: impl Fn(&str) -> Result<Vec<u8>, CryptoError>,
) -> Result<Value, ServiceError> {
    let result = unwrap(reply, open);
    if let Err(error @ (ServiceError::Refused { .. } | ServiceError::Protocol)) = &result {
        log::info!("{error}");
    }
    result
}

fn unwrap(
    reply: &Reply,
    open: impl Fn(&str) -> Result<Vec<u8>, CryptoError>,
) -> Result<Value, ServiceError> {
    if reply.status != 200 {
        return Err(ServiceError::Http(reply.status));
    }
    let body = decompress(&reply.body)?;
    let envelope: Value = serde_json::from_slice(&body).map_err(|_| ServiceError::Protocol)?;
    if !envelope.is_object() {
        return Err(ServiceError::Protocol);
    }
    let data = take_data(envelope)?;
    let Value::String(sealed) = data else {
        return Ok(data);
    };
    let plain = open(&sealed).map_err(|_| ServiceError::Protocol)?;
    let inner: Value = serde_json::from_slice(&plain).map_err(|_| ServiceError::Protocol)?;
    if inner.get("error_code").is_none() {
        return Ok(inner);
    }
    Ok(match take_data(inner)? {
        Value::String(text) => serde_json::from_str(&text).unwrap_or(Value::String(text)),
        data => data,
    })
}

/// Describes an answer for the log: the service's names of its fields and how much they hold,
/// never what. Names that are not plain words could be ids and are left out.
pub fn shape(value: &Value) -> String {
    let size = |value: &Value| match value {
        Value::Array(list) => format!("[{}]", list.len()),
        Value::Object(map) => format!("{{{}}}", map.len()),
        Value::String(text) => format!("text of {}", text.len()),
        Value::Null => "null".to_owned(),
        _ => "value".to_owned(),
    };
    let Value::Object(map) = value else {
        return size(value);
    };
    let word = |name: &&String| {
        name.len() <= 40 && name.chars().all(|c| c.is_ascii_alphabetic() || c == '_')
    };
    let fields: Vec<_> = map
        .keys()
        .filter(word)
        .map(|name| format!("{name} {}", size(&map[name])))
        .collect();
    format!("{} fields: {}", map.len(), fields.join(", "))
}

fn take_data(mut envelope: Value) -> Result<Value, ServiceError> {
    let data = envelope
        .get_mut("data")
        .map(Value::take)
        .unwrap_or_default();
    match envelope
        .get("error_code")
        .and_then(Value::as_i64)
        .unwrap_or(0)
    {
        0 => Ok(data),
        code => Err(ServiceError::Refused { code, data }),
    }
}

/// Some answers are compressed without a header that says so.
fn decompress(body: &[u8]) -> Result<Cow<'_, [u8]>, ServiceError> {
    if !body.starts_with(&[0x1f, 0x8b]) {
        return Ok(Cow::Borrowed(body));
    }
    let mut plain = Vec::new();
    let limit = HttpClient::MAX_BODY as u64;
    match GzDecoder::new(body).take(limit + 1).read_to_end(&mut plain) {
        Ok(size) if size as u64 <= limit => Ok(Cow::Owned(plain)),
        _ => Err(ServiceError::Protocol),
    }
}
