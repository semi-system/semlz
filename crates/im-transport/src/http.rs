use std::sync::Arc;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use reqwest::header::{
    CONTENT_RANGE, CONTENT_TYPE, COOKIE, HeaderMap, HeaderValue, LOCATION, ORIGIN, RANGE, REFERER,
};
use reqwest::{Client, RequestBuilder, redirect};
use tokio::time::timeout;
use url::Url;

use crate::{Credentials, NetError, Socket, is_trusted, serves_files};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const REPLY_TIMEOUT: Duration = Duration::from_secs(20);
/// For questions that the server answers only once something has happened.
const PATIENT_TIMEOUT: Duration = Duration::from_secs(65);
/// Large files take as long as they take, as long as something arrives.
/// What the server says about the file that a piece belongs to.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// Of the whole file, if that is known.
    pub size: Option<u64>,
    /// Whether it can be asked for from any place on.
    pub can_begin_anywhere: bool,
}

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(6 * 3600);
const STALLED: Duration = Duration::from_secs(30);
const MAX_REDIRECTS: usize = 4;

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

    /// Sends a piece of a file in a form, after a field of words if there is one.
    pub(crate) async fn post_piece(
        &self,
        url: Url,
        words: Option<(&str, &str)>,
        field: &str,
        file_name: &str,
        piece: Bytes,
        credentials: &Credentials,
    ) -> Result<Reply, NetError> {
        self.check(&url)?;
        let name = name_of(&url);
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).map_err(|_| NetError::Offline)?;
        let boundary: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        // As browsers do it: a name must not be able to end the header it stands in.
        let file_name = file_name
            .replace('"', "%22")
            .replace('\r', "%0D")
            .replace('\n', "%0A");
        let words = words.map(|(name, value)| {
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
        });
        let words = words.unwrap_or_default();
        let head = format!(
            "{words}--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{file_name}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        );
        let tail = format!("\r\n--{boundary}--\r\n");
        let body = [head.as_bytes(), &piece, tail.as_bytes()].concat();
        let request = self
            .client
            .post(url)
            .timeout(self.patience * 2)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body);
        report(name, send(request, Some(credentials)).await)
    }

    /// Fetches a file that needs no credentials and hands it over piece by piece, with its whole
    /// size if that is known. `sink` ends the download by returning false. Any status but 200 is
    /// returned without a piece.
    pub async fn download(
        &self,
        url: Url,
        mut sink: impl FnMut(&[u8], Option<u64>) -> bool,
    ) -> Result<u16, NetError> {
        let sink = |piece: &[u8], part: Part| sink(piece, part.size);
        self.pieces(url, None, sink).await
    }

    /// The same from a place inside of the file on. The status is 206 if the server knows how to do that. Otherwise it only
    /// hands over pieces if that place is the beginning.
    pub async fn download_from(
        &self,
        url: Url,
        from: u64,
        sink: impl FnMut(&[u8], Part) -> bool,
    ) -> Result<u16, NetError> {
        self.pieces(url, Some(from), sink).await
    }

    async fn pieces(
        &self,
        mut url: Url,
        from: Option<u64>,
        mut sink: impl FnMut(&[u8], Part) -> bool,
    ) -> Result<u16, NetError> {
        for _ in 0..=MAX_REDIRECTS {
            if url.scheme() == "http" && !self.trusts(&url) {
                let _ = url.set_scheme("https");
            }
            if !serves_files(&url) {
                self.check(&url).inspect_err(|_| {
                    // The server alone, as below.
                    let name = url.host_str().unwrap_or_default();
                    log::warn!("no file is fetched from {name}, over {}", url.scheme());
                })?;
            } else if self.allow_loopback {
                return Err(NetError::Offline); // Tests never reach the real service.
            }
            // Only the server: the rest of the address can name people.
            let name = url.host_str().unwrap_or_default().to_owned();
            let mut request = self.client.get(url.clone()).timeout(DOWNLOAD_TIMEOUT);
            if let Some(from) = from {
                request = request.header(RANGE, format!("bytes={from}-"));
            }
            let answer = timeout(STALLED.min(self.patience), request.send()).await;
            let answer = answer.map_err(|_| NetError::NoReply);
            let answer = answer.and_then(|answer| answer.map_err(cause));
            let mut response =
                answer.inspect_err(|error| log::warn!("no file from {name}: {error}"))?;
            log::info!("a file from {name}: {}", response.status().as_u16());
            if let (true, Some(place)) = (
                response.status().is_redirection(),
                response.headers().get(LOCATION),
            ) {
                let place = place.to_str().ok().and_then(|place| url.join(place).ok());
                url = place.ok_or(NetError::BlockedHost)?;
                continue;
            }
            let status = response.status().as_u16();
            let part = match (status, from) {
                (200, None | Some(0)) => Part {
                    size: response.content_length(),
                    can_begin_anywhere: false,
                },
                (206, Some(from)) => {
                    let range = response.headers().get(CONTENT_RANGE);
                    let range = range.and_then(|range| range.to_str().ok());
                    // Bytes of another place would be taken for these.
                    let size = range.and_then(|range| size_in(range, from));
                    Part {
                        size: Some(size.ok_or(NetError::NoReply)?),
                        can_begin_anywhere: true,
                    }
                }
                _ => return Ok(status),
            };
            loop {
                let piece = timeout(STALLED.min(self.patience), response.chunk()).await;
                match piece.map_err(|_| NetError::NoReply)?.map_err(cause)? {
                    None => return Ok(status),
                    Some(piece) if !sink(&piece, part) => return Err(NetError::TooLarge),
                    Some(_) => {}
                }
            }
        }
        Err(NetError::BlockedHost)
    }

    /// Whether this client would send credentials to the address.
    pub fn trusts(&self, url: &Url) -> bool {
        is_trusted(url) || (self.allow_loopback && url.host_str() == Some("127.0.0.1"))
    }

    /// Whether this client would fetch a file from the address.
    pub fn fetches_from(&self, url: &Url) -> bool {
        serves_files(url) || self.trusts(url)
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
        // Tests never reach the real service, not even by mistake.
        if self.allow_loopback && self.trusts(url) && url.host_str() != Some("127.0.0.1") {
            return Err(NetError::Offline);
        }
        if self.trusts(url) {
            Ok(())
        } else {
            Err(NetError::BlockedHost)
        }
    }
}

/// Of the whole file, out of `bytes 100-199/8000`, if that begins at `from`.
fn size_in(range: &str, from: u64) -> Option<u64> {
    let (part, size) = range.strip_prefix("bytes ")?.split_once('/')?;
    let start: u64 = part.split_once('-')?.0.trim().parse().ok()?;
    let size: u64 = size.trim().parse().ok()?;
    (start == from && size > from).then_some(size)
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

fn cause(error: reqwest::Error) -> NetError {
    if error.is_connect() || error.is_builder() {
        NetError::Offline
    } else {
        NetError::NoReply
    }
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
    let mut response = request.send().await.map_err(cause)?;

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
