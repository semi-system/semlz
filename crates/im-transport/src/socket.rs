use std::time::Duration;

use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use reqwest::header::{COOKIE, HeaderValue, ORIGIN, REFERER, USER_AGENT};
use serde_json::Value;
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use url::Url;

use crate::{Credentials, Frame, FrameCodec, NetError, encode_frame, is_trusted};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq)]
pub enum SocketEvent {
    Frame(Frame),
    /// Something arrived that needs no action, but proves that the connection works.
    Alive,
    Closed(Option<u16>),
}

pub struct Socket {
    stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
    codec: FrameCodec,
}

impl Socket {
    pub async fn connect(
        url: Url,
        credentials: &Credentials,
        user_agent: &str,
    ) -> Result<Self, NetError> {
        if !is_trusted(&url) {
            return Err(NetError::BlockedHost);
        }
        Self::open(url, credentials, user_agent).await
    }

    /// Accepts any address, including an unencrypted one on this machine.
    #[cfg(feature = "test-support")]
    pub async fn connect_for_tests(
        url: Url,
        credentials: &Credentials,
        user_agent: &str,
    ) -> Result<Self, NetError> {
        Self::open(url, credentials, user_agent).await
    }

    async fn open(url: Url, credentials: &Credentials, user_agent: &str) -> Result<Self, NetError> {
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|_| NetError::BlockedHost)?;
        let headers = request.headers_mut();
        headers.insert(ORIGIN, HeaderValue::from_static(crate::ORIGIN));
        headers.insert(REFERER, HeaderValue::from_static(crate::REFERER));
        let value = |text: &str| HeaderValue::from_str(text).map_err(|_| NetError::Offline);
        headers.insert(USER_AGENT, value(user_agent)?);
        let mut cookie = value(&credentials.header())?;
        cookie.set_sensitive(true);
        headers.insert(COOKIE, cookie);

        match timeout(CONNECT_TIMEOUT, connect_async(request)).await {
            Ok(Ok((stream, _))) => Ok(Self {
                stream,
                codec: FrameCodec::default(),
            }),
            _ => Err(NetError::Offline),
        }
    }

    pub async fn next(&mut self) -> Result<SocketEvent, NetError> {
        Ok(match self.stream.next().await {
            Some(Ok(Message::Binary(bytes))) => self
                .codec
                .decode(&bytes)
                .map_or(SocketEvent::Alive, SocketEvent::Frame),
            Some(Ok(Message::Close(reason))) => SocketEvent::Closed(reason.map(|r| r.code.into())),
            None => SocketEvent::Closed(None),
            Some(Ok(_)) => SocketEvent::Alive, // Pings are answered by the library.
            Some(Err(_)) => return Err(NetError::NoReply),
        })
    }

    pub async fn send(&mut self, cmd: u16, sub: u8, body: &Value) -> Result<(), NetError> {
        self.write(Message::binary(encode_frame(cmd, sub, body)))
            .await
    }

    pub async fn ping(&mut self) -> Result<(), NetError> {
        self.write(Message::Ping(Bytes::new())).await
    }

    async fn write(&mut self, message: Message) -> Result<(), NetError> {
        self.stream
            .send(message)
            .await
            .map_err(|_| NetError::NoReply)
    }
}
