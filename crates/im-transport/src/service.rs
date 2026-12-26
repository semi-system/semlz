use im_crypto::CryptoError;
use serde_json::Value;

use crate::{AuthorizedSession, HttpClient, NetError, Reply, Service, ServiceError, open_reply};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

impl HttpClient {
    /// A request of a signed-in account: see "Sau khi đăng nhập" in envelope.md. The next
    /// address is tried only when the server cannot have acted on the request.
    pub async fn call(
        &self,
        session: &AuthorizedSession,
        service: Service,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, ServiceError> {
        let sealed = body.map(|body| session.key.seal(body.to_string().as_bytes()));
        let open = |data: &str| -> Result<Vec<u8>, CryptoError> { session.key.open(data) };
        let mut last = ServiceError::Protocol;
        for host in session
            .endpoints
            .services
            .get(&service)
            .into_iter()
            .flatten()
        {
            let mut url = host.join(path).map_err(|_| ServiceError::Protocol)?;
            url.query_pairs_mut()
                .append_pair("zpw_ver", &session.profile.api_version.to_string())
                .append_pair("zpw_type", &session.profile.api_type.to_string());
            let credentials = Some(&session.credentials);
            let reply: Result<Reply, NetError> = match (method, &sealed) {
                (Method::Get, sealed) => {
                    if let Some(params) = sealed {
                        url.query_pairs_mut().append_pair("params", params);
                    }
                    self.get(url, credentials).await
                }
                (Method::Post, sealed) => {
                    let params = sealed.as_deref().unwrap_or_default();
                    self.post_form(url, &[("params", params)], credentials)
                        .await
                }
            };
            last = match reply {
                Err(NetError::Offline) => NetError::Offline.into(),
                Ok(reply) if reply.status == 404 => ServiceError::Http(404),
                reply => return open_reply(&reply?, open),
            };
        }
        Err(last)
    }
}
