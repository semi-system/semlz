use url::{Host, Url};

const DOMAINS: [&str; 4] = ["zalo.me", "zaloapp.com", "zdn.vn", "zadn.vn"];

/// Whether credentials may be sent to this address.
pub fn is_trusted(url: &Url) -> bool {
    let Some(Host::Domain(host)) = url.host() else {
        return false;
    };
    let ours = DOMAINS.iter().any(|domain| {
        host.strip_suffix(domain)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    });
    ours && matches!(url.scheme(), "https" | "wss")
        && url.port().is_none() // The standard port is never listed.
        && url.username().is_empty()
        && url.password().is_none()
}
