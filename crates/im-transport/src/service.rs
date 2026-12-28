use bytes::Bytes;
use im_crypto::CryptoError;
use serde_json::{Value, json};

use crate::{
    AuthorizedSession, HttpClient, NetError, Reply, Service, ServiceError, open_reply, record,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

impl HttpClient {
    /// A request of a signed-in account: see "After signing in" in envelope.md. The next
    /// address is tried only when the server cannot have acted on the request. A body of null is sent
    /// as an empty text.
    pub async fn call(
        &self,
        session: &AuthorizedSession,
        service: Service,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, ServiceError> {
        let result = self.exchange(session, service, method, path, body).await;
        let request = || json!({"service": service.name(), "method": method.name(), "path": path, "params": body});
        note(path, request, &result);
        result
    }

    async fn exchange(
        &self,
        session: &AuthorizedSession,
        service: Service,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, ServiceError> {
        let plain = body.map(|body| {
            if body.is_null() {
                String::new()
            } else {
                body.to_string()
            }
        });
        let sealed = plain.map(|plain| session.key.seal(plain.as_bytes()));
        let open = |data: &str| -> Result<Vec<u8>, CryptoError> { session.key.open(data) };
        let mut last = ServiceError::Protocol;
        let hosts = match service {
            Service::Account => std::slice::from_ref(&session.endpoints.auth),
            listed => session
                .endpoints
                .services
                .get(&listed)
                .map_or(&[][..], Vec::as_slice),
        };
        for host in hosts {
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

    /// Sends a piece of a file: see "Uploading" in media.md. `kind` goes beside the sealed parameters, if there is one.
    pub async fn upload(
        &self,
        session: &AuthorizedSession,
        path: &str,
        kind: Option<u32>,
        params: &Value,
        file_name: &str,
        piece: Bytes,
    ) -> Result<Value, ServiceError> {
        let hosts = session.endpoints.services.get(&Service::File);
        let host = hosts.and_then(|hosts| hosts.first());
        let mut url = host
            .and_then(|host| host.join(path).ok())
            .ok_or(ServiceError::Protocol)?;
        if let Some(kind) = kind {
            url.query_pairs_mut().append_pair("type", &kind.to_string());
        }
        url.query_pairs_mut()
            .append_pair("zpw_ver", &session.profile.api_version.to_string())
            .append_pair("zpw_type", &session.profile.api_type.to_string())
            .append_pair("params", &session.key.seal(params.to_string().as_bytes()));
        // Pictures of groups and people come without a kind, and in another field.
        let field = if kind.is_some() {
            "chunkContent"
        } else {
            "fileContent"
        };
        let reply = self
            .post_piece(url, None, field, file_name, piece, &session.credentials)
            .await?;
        let result = open_reply(&reply, |data| session.key.open(data));
        let request = || json!({"service": "file", "method": "POST", "path": path, "query": {"type": kind}, "params": params});
        note(path, request, &result);
        result
    }
}

impl HttpClient {
    /// Sends a piece of a backup for the phone. Unlike with other files, the parameters are in the form as well.
    pub async fn upload_backup(
        &self,
        session: &AuthorizedSession,
        path: &str,
        params: &Value,
        piece: Bytes,
    ) -> Result<Value, ServiceError> {
        let hosts = session.endpoints.services.get(&Service::Backup);
        let host = hosts.and_then(|hosts| hosts.first());
        let mut url = host
            .and_then(|host| host.join(path).ok())
            .ok_or(ServiceError::Protocol)?;
        url.query_pairs_mut()
            .append_pair("zpw_ver", &session.profile.api_version.to_string())
            .append_pair("zpw_type", &session.profile.api_type.to_string());
        let sealed = session.key.seal(params.to_string().as_bytes());
        let words = Some(("param", &*sealed));
        let credentials = &session.credentials;
        let reply = self
            .post_piece(url, words, "file_data", "backup_chunk", piece, credentials)
            .await?;
        let result = open_reply(&reply, |data| session.key.open(data));
        let request = || json!({"service": Service::Backup.name(), "method": "POST", "path": path, "params": params});
        note(path, request, &result);
        result
    }
}

/// For the contract, if this program was built to record it.
pub fn note(path: &str, request: impl FnOnce() -> Value, result: &Result<Value, ServiceError>) {
    let name = path.trim_start_matches('/').replace('/', ".");
    match result {
        Ok(response) => record::exchange(&name, request, Ok(response)),
        Err(ServiceError::Refused { code, .. }) => record::exchange(&name, request, Err(*code)),
        Err(_) => {}
    }
}
