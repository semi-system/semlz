use url::{Host, Url};

const DOMAINS: [&str; 4] = ["zalo.me", "zaloapp.com", "zdn.vn", "zadn.vn"];
/// Where the service keeps files besides: films at `dlmd.me`, files at `dlfl.vn`. They get no credentials.
const FILE_DOMAINS: [&str; 7] = [
    "dlfl.vn",
    "dlfl.me",
    "dlfl.info",
    "dlmd.me",
    "mdchat.me",
    "flchat.vn",
    "pchat.vn",
];

/// Whether credentials may be sent to this address.
pub fn is_trusted(url: &Url) -> bool {
    belongs_to(url, &DOMAINS)
}

/// Whether files may be fetched from this address, without credentials.
pub fn serves_files(url: &Url) -> bool {
    is_trusted(url) || belongs_to(url, &FILE_DOMAINS)
}

fn belongs_to(url: &Url, domains: &[&str]) -> bool {
    let Some(Host::Domain(host)) = url.host() else {
        return false;
    };
    let ours = domains.iter().any(|domain| {
        host.strip_suffix(domain)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    });
    ours && matches!(url.scheme(), "https" | "wss")
        && url.port().is_none() // The standard port is never listed.
        && url.username().is_empty()
        && url.password().is_none()
}
