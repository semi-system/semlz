use std::time::Duration;

use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use reqwest::header::{COOKIE, HeaderValue, ORIGIN, REFERER, USER_AGENT};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};
use url::Url;

use crate::{Credentials, Frame, FrameCodec, NetError, encode_frame, record};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Send small frames at once. The system would otherwise hold them back to combine them.
const NO_DELAY: bool = true;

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
    /// Whoever calls this has checked the address.
    pub(crate) async fn open(
        url: Url,
        credentials: &Credentials,
        user_agent: &str,
    ) -> Result<Self, NetError> {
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

        match timeout(
            CONNECT_TIMEOUT,
            connect_async_with_config(request, None, NO_DELAY),
        )
        .await
        {
            Ok(Ok((stream, _))) => {
                log::info!("socket open");
                Ok(Self {
                    stream,
                    codec: FrameCodec::default(),
                })
            }
            _ => {
                log::info!("socket could not be opened");
                Err(NetError::Offline)
            }
        }
    }

    pub async fn next(&mut self) -> Result<SocketEvent, NetError> {
        Ok(match self.stream.next().await {
            Some(Ok(Message::Binary(bytes))) => match self.codec.decode(&bytes) {
                Some(frame) => {
                    let name = format!("socket.{}-{}", frame.cmd, frame.sub);
                    let request = || json!({"cmd": frame.cmd, "sub": frame.sub});
                    record::exchange(&name, request, Ok(&frame.body));
                    SocketEvent::Frame(frame)
                }
                None => {
                    log::info!("a frame of {} bytes could not be read", bytes.len());
                    SocketEvent::Alive
                }
            },
            Some(Ok(Message::Close(reason))) => {
                let code = reason.map(|r| r.code.into());
                log::info!("socket closed with {code:?}");
                SocketEvent::Closed(code)
            }
            None => SocketEvent::Closed(None),
            Some(Ok(_)) => SocketEvent::Alive, // Pings are answered by the library.
            Some(Err(_)) => return Err(NetError::NoReply),
        })
    }

    pub async fn send(&mut self, cmd: u16, sub: u8, body: &Value) -> Result<(), NetError> {
        let request = || json!({"cmd": cmd, "sub": sub, "body": body});
        let name = format!("socket.{cmd}-{sub}.sent");
        record::exchange(&name, request, Ok(&Value::Null));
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
