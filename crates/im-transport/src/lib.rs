//! Encrypted connections to the service. Knows frames and forms, not what they mean, and keeps
//! no state that belongs to an account: whoever sends a request passes the credentials.

mod backoff;
mod credentials;
mod envelope;
mod frame;
mod hosts;
mod http;
pub mod record;
mod service;
mod session;
mod socket;

use std::fmt;

pub use backoff::Backoff;
pub use credentials::Credentials;
pub use envelope::{ServiceError, open_reply, shape};
pub use frame::{Frame, FrameCodec, encode_frame};
pub use hosts::{is_trusted, serves_files};
pub use http::{HttpClient, Part, Reply};
pub use service::{Method, note};
pub use session::{AuthorizedSession, DeviceIdentity, Endpoints, Service, SessionProfile};
pub use socket::{Socket, SocketEvent};

const ORIGIN: &str = "https://chat.zalo.me";
const REFERER: &str = "https://chat.zalo.me/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    /// No connection was made, so the server cannot have seen the request.
    Offline,
    /// The request may have arrived, but no complete answer came back.
    NoReply,
    BlockedHost,
    /// Larger than whoever asked was ready to take.
    TooLarge,
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Offline => "no connection",
            Self::NoReply => "the connection ended before an answer",
            Self::BlockedHost => "address is not part of the service",
            Self::TooLarge => "the answer is too large",
        })
    }
}

impl std::error::Error for NetError {}
