use std::sync::Arc;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use reqwest::header::{COOKIE, HeaderMap, HeaderValue, ORIGIN, REFERER};
use reqwest::{Client, RequestBuilder, redirect};
use url::Url;

use crate::{Credentials, NetError, Socket, is_trusted};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const REPLY_TIMEOUT: Duration = Duration::from_secs(20);
/// For questions that the server answers only once something has happened.
const PATIENT_TIMEOUT: Duration = Duration::from_secs(65);

/// Shared by all accounts. It has no cookie store of its own.
#[derive(Clone)]
pub struct HttpClient {
    client: Client,
    user_agent: Arc<str>,
    allow_loopback: bool,
    patience: Duration,
}

#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl HttpClient {
    pub const MAX_BODY: usize = 32 * 1024 * 1024;

    /// # Panics
    /// If the system's TLS certificates cannot be loaded.
    pub fn new(user_agent: &str) -> Self {
        Self {
            patience: PATIENT_TIMEOUT,
            ..Self::build(user_agent, CONNECT_TIMEOUT, REPLY_TIMEOUT, false)
        }
    }

    /// Also accepts servers on this machine, without encryption.
    #[cfg(feature = "test-support")]
    pub fn for_tests(user_agent: &str, reply_timeout: Duration) -> Self {
        Self::build(user_agent, reply_timeout / 2, reply_timeout, true)
    }

    /// `connect_timeout` has to be the shorter one: a request that runs out of time while still
    /// connecting must be reported as never sent.
    fn build(
        user_agent: &str,
        connect_timeout: Duration,
        reply_timeout: Duration,
        allow_loopback: bool,
    ) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert(ORIGIN, HeaderValue::from_static(crate::ORIGIN));
        headers.insert(REFERER, HeaderValue::from_static(crate::REFERER));
        let client = Client::builder()
            .user_agent(user_agent)
            .default_headers(headers)
            .connect_timeout(connect_timeout)
            .timeout(reply_timeout)
            // Following one could carry an account's cookies to another address.
            .redirect(redirect::Policy::none())
            .http1_only()
            .build()
            .expect("TLS could not be set up");
        Self {
            client,
            user_agent: user_agent.into(),
            allow_loopback,
            patience: reply_timeout,
        }
    }

    pub async fn get(
        &self,
        url: Url,
        credentials: Option<&Credentials>,
    ) -> Result<Reply, NetError> {
        self.check(&url)?;
        let name = name_of(&url);
        report(name, send(self.client.get(url), credentials).await)
    }

    /// Like [`Self::get`], but gives the server a minute to answer.
    pub async fn get_patiently(
        &self,
        url: Url,
        credentials: Option<&Credentials>,
    ) -> Result<Reply, NetError> {
        self.check(&url)?;
        let name = name_of(&url);
        let request = self.client.get(url).timeout(self.patience);
        report(name, send(request, credentials).await)
    }

    pub async fn post_form(
        &self,
        url: Url,
        form: &[(&str, &str)],
        credentials: Option<&Credentials>,
    ) -> Result<Reply, NetError> {
        self.check(&url)?;
        let name = name_of(&url);
        report(
            name,
            send(self.client.post(url).form(form), credentials).await,
        )
    }

    /// Whether this client would send credentials to the address.
    pub fn trusts(&self, url: &Url) -> bool {
        is_trusted(url) || (self.allow_loopback && url.host_str() == Some("127.0.0.1"))
    }

    pub async fn open_socket(
        &self,
        url: Url,
        credentials: &Credentials,
    ) -> Result<Socket, NetError> {
        self.check(&url)?;
        Socket::open(url, credentials, &self.user_agent).await
    }

    fn check(&self, url: &Url) -> Result<(), NetError> {
        if self.trusts(url) {
            Ok(())
        } else {
            Err(NetError::BlockedHost)
        }
    }
}

/// The address without its parameters, which are nobody's business.
fn name_of(url: &Url) -> String {
    format!("{}{}", url.host_str().unwrap_or_default(), url.path())
}

fn report(name: String, result: Result<Reply, NetError>) -> Result<Reply, NetError> {
    match &result {
        Ok(reply) => log::info!("{name}: {}", reply.status),
        Err(error) => log::info!("{name}: {error}"),
    }
    result
}

async fn send(
    mut request: RequestBuilder,
    credentials: Option<&Credentials>,
) -> Result<Reply, NetError> {
    if let Some(header) = credentials
        .map(Credentials::header)
        .filter(|h| !h.is_empty())
    {
        let mut value = HeaderValue::from_str(&header).map_err(|_| NetError::Offline)?;
        value.set_sensitive(true);
        request = request.header(COOKIE, value);
    }
    let mut response = request.send().await.map_err(|error| {
        if error.is_connect() || error.is_builder() {
            NetError::Offline
        } else {
            NetError::NoReply
        }
    })?;

    let mut body = BytesMut::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NetError::NoReply)? {
        if body.len() + chunk.len() > HttpClient::MAX_BODY {
            return Err(NetError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Reply {
        status: response.status().as_u16(),
        headers: std::mem::take(response.headers_mut()),
        body: body.freeze(),
    })
}
