use std::collections::BTreeMap;
use std::fmt;

use reqwest::header::{HeaderMap, SET_COOKIE};
use zeroize::Zeroizing;

/// The cookies of one account. Wiped from memory when dropped, hidden from debug output.
#[derive(Clone, Default)]
pub struct Credentials(BTreeMap<String, Zeroizing<String>>);

impl Credentials {
    /// An empty value removes the cookie.
    pub fn set(&mut self, name: &str, value: &str) {
        if name.is_empty() || value.is_empty() {
            self.0.remove(name);
        } else {
            self.0
                .insert(name.to_owned(), Zeroizing::new(value.to_owned()));
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// Takes over the cookies a server set, including removals.
    pub fn absorb(&mut self, headers: &HeaderMap) {
        for cookie in headers
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
        {
            let mut parts = cookie.split(';');
            let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
                continue;
            };
            let value = value.trim();
            let gone = value.eq_ignore_ascii_case("EXPIRED") || parts.any(removes);
            self.set(name.trim(), if gone { "" } else { value });
        }
    }

    /// `a=1; b=2`, as sent to the server and as stored, encrypted, on this machine.
    pub fn header(&self) -> Zeroizing<String> {
        let mut header = Zeroizing::new(String::new());
        for (name, value) in &self.0 {
            if !header.is_empty() {
                header.push_str("; ");
            }
            header.push_str(name);
            header.push('=');
            header.push_str(value);
        }
        header
    }

    pub fn from_header(header: &str) -> Self {
        let mut credentials = Self::default();
        for (name, value) in header.split("; ").filter_map(|pair| pair.split_once('=')) {
            credentials.set(name, value);
        }
        credentials
    }
}

/// Whether a cookie attribute asks for the cookie to be deleted.
fn removes(attribute: &str) -> bool {
    let Some((name, value)) = attribute.split_once('=') else {
        return false;
    };
    match name.trim().to_ascii_lowercase().as_str() {
        "max-age" => value
            .trim()
            .parse::<i64>()
            .is_ok_and(|seconds| seconds <= 0),
        // Servers delete with the start of Unix time; other dates only shorten a session.
        "expires" => value.contains("1970") || value.contains("1969"),
        _ => false,
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}
