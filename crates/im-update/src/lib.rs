//! Finds newer versions of the application and fetches them. Whoever publishes a release signs the list of
//! its checksums; what does not fit the key in here is never handed over.

mod cisco;

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bytes::Bytes;
use ed25519_dalek::{Signature, VerifyingKey};
use im_model::ErrorCode;
use reqwest::header::LOCATION;
use reqwest::{Client, Response, redirect};
use sha2::{Digest, Sha256};
use tokio::time::timeout;
use url::Url;

pub use cisco::OpenH264File;

/// The public half of the key that signs releases, in hexadecimal digits.
const KEY: &str = include_str!("../../../packaging/update.pub");
/// The pages for people. Programs that do not sign in are only answered 60 times an hour by the other interface, and many
/// homes can share one address.
const RELEASES: &str = "https://github.com/semi-system/semlz/releases/";
const SUMS: &str = "SHA256SUMS";
const SIGNATURE: &str = "SHA256SUMS.sig";
const LARGEST_PACKAGE: u64 = 400 << 20;
const LARGEST_TEXT: u64 = 1 << 20;
const PATIENCE: Duration = Duration::from_secs(30);

/// A version that is newer than the one that asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub page: String,
}

/// Where releases are, and who has to have signed them.
#[derive(Clone)]
pub struct Updates {
    client: Client,
    /// Does not go where it is sent, but says where that is.
    asker: Client,
    releases: Url,
    key: VerifyingKey,
    /// Only for tests.
    loopback: bool,
}

impl Updates {
    /// `name` is how the application introduces itself. It says nothing about the person.
    ///
    /// # Panics
    /// If the system's TLS certificates cannot be loaded, or the key in here is none.
    pub fn new(name: &str) -> Self {
        let releases = Url::parse(RELEASES).expect("a constant address");
        let key = read_key(KEY.trim()).expect("a constant key");
        Self::with(name, releases, key, false)
    }

    fn with(name: &str, releases: Url, key: VerifyingKey, loopback: bool) -> Self {
        let client = |redirects| {
            Client::builder()
                .user_agent(name)
                .connect_timeout(PATIENCE)
                .https_only(!loopback)
                .redirect(redirects)
                .build()
                .expect("TLS could not be set up")
        };
        Self {
            client: client(redirect::Policy::limited(5)),
            asker: client(redirect::Policy::none()),
            releases,
            key,
            loopback,
        }
    }

    /// Another place and another key.
    #[doc(hidden)]
    pub fn for_tests(releases: Url, key: [u8; 32]) -> Self {
        let key = VerifyingKey::from_bytes(&key).expect("a key");
        Self::with("Tests", releases, key, true)
    }

    /// `None` if there is nothing newer than `current`.
    pub async fn look(&self, current: &str) -> Result<Option<Release>, ErrorCode> {
        // It sends whoever asks to the page of the newest one, or to the list while there is none.
        let asked = self.asker.get(self.address("latest")?).send();
        let answer = timeout(PATIENCE, asked).await;
        let answer = answer
            .map_err(|_| ErrorCode::Timeout)?
            .map_err(|_| ErrorCode::Network)?;
        let place = answer.headers().get(LOCATION);
        let page = match (answer.status().as_u16(), place) {
            (301 | 302 | 303 | 307 | 308, Some(place)) => place.to_str().unwrap_or_default(),
            (404, _) => return Ok(None),
            (403 | 429, _) => return Err(ErrorCode::RateLimited),
            _ => return Err(ErrorCode::Network),
        };
        let page = self.releases.join(page).map_err(|_| ErrorCode::Internal)?;
        if page.path().trim_end_matches('/') == self.releases.path().trim_end_matches('/') {
            return Ok(None);
        }
        let start = format!("{}tag/v", self.releases);
        let version = page
            .as_str()
            .strip_prefix(&start)
            .ok_or(ErrorCode::Internal)?;
        let newer =
            number(version).ok_or(ErrorCode::Internal)? > number(current).unwrap_or_default();
        if !newer {
            return Ok(None);
        }
        log::info!("version {version} is there");
        Ok(Some(Release {
            version: version.to_owned(),
            page: page.to_string(),
        }))
    }

    fn address(&self, place: &str) -> Result<Url, ErrorCode> {
        self.releases.join(place).map_err(|_| ErrorCode::Internal)
    }

    /// Fetches the file of the release whose name ends like that, once it is certain that it comes from us.
    /// `progress` hears how much of how much is there.
    pub async fn download(
        &self,
        release: &Release,
        ending: &str,
        folder: &Path,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<PathBuf, ErrorCode> {
        let file = |name: &str| self.address(&format!("download/v{}/{name}", release.version));
        let sums = self.fetch(&file(SUMS)?, LARGEST_TEXT).await?;
        let signature = self.fetch(&file(SIGNATURE)?, LARGEST_TEXT).await?;
        let signature = Signature::from_slice(&signature).map_err(|_| refused("its form"))?;
        self.key
            .verify_strict(&sums, &signature)
            .map_err(|_| refused("its signature"))?;
        let sums = String::from_utf8(sums).map_err(|_| refused("its list"))?;
        // An older release was signed as well, so the name has to fit the version that was promised.
        let version = format!("-{}-", release.version);
        let (expected, name) = sums
            .lines()
            .filter_map(|line| line.split_once("  "))
            .find(|(_, name)| name.ends_with(ending) && name.contains(&version))
            .ok_or(ErrorCode::NotFound)?;
        if name.contains(['/', '\\']) {
            return Err(refused("its package"));
        }
        let mut response = self.ask(&file(name)?).await?;
        // Not everybody says how much it will be.
        let size = response.content_length().unwrap_or(0);
        if size > LARGEST_PACKAGE {
            return Err(refused("its package"));
        }
        std::fs::create_dir_all(folder).map_err(|_| ErrorCode::Unavailable)?;
        let path = folder.join(name);
        let (mut hash, mut done) = (Sha256::new(), 0);
        let mut file = std::fs::File::create(&path).map_err(|_| ErrorCode::Unavailable)?;
        while let Some(piece) = next(&mut response).await? {
            done += piece.len() as u64;
            if done > LARGEST_PACKAGE {
                break;
            }
            hash.update(&piece);
            file.write_all(&piece).map_err(|_| ErrorCode::Unavailable)?;
            progress(done, size.max(done));
        }
        file.sync_all().map_err(|_| ErrorCode::Unavailable)?;
        drop(file);
        if hexadecimal(&hash.finalize()) != expected.to_ascii_lowercase() {
            let _ = std::fs::remove_file(&path);
            return Err(refused("its checksum"));
        }
        Ok(path)
    }

    async fn ask(&self, url: &Url) -> Result<Response, ErrorCode> {
        let host = url.host_str().unwrap_or_default();
        if host != "github.com" && !self.loopback {
            return Err(refused("its address"));
        }
        let answer = timeout(PATIENCE, self.client.get(url.clone()).send()).await;
        let answer = answer
            .map_err(|_| ErrorCode::Timeout)?
            .map_err(|_| ErrorCode::Network)?;
        match answer.status().as_u16() {
            200 => Ok(answer),
            404 => Err(ErrorCode::NotFound),
            403 | 429 => Err(ErrorCode::RateLimited),
            _ => Err(ErrorCode::Network),
        }
    }

    async fn fetch(&self, url: &Url, most: u64) -> Result<Vec<u8>, ErrorCode> {
        let mut answer = self.ask(url).await?;
        let mut bytes = Vec::new();
        while let Some(piece) = next(&mut answer).await? {
            bytes.extend_from_slice(&piece);
            if bytes.len() as u64 > most {
                return Err(refused("its size"));
            }
        }
        Ok(bytes)
    }
}

async fn next(response: &mut Response) -> Result<Option<Bytes>, ErrorCode> {
    let piece = timeout(PATIENCE, response.chunk()).await;
    piece
        .map_err(|_| ErrorCode::Timeout)?
        .map_err(|_| ErrorCode::Network)
}

fn refused(why: &str) -> ErrorCode {
    log::warn!("a new version was refused because of {why}");
    ErrorCode::Rejected
}

fn read_key(digits: &str) -> Option<VerifyingKey> {
    let mut key = [0; 32];
    if digits.len() != 64 {
        return None;
    }
    for (place, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(digits.get(place * 2..place * 2 + 2)?, 16).ok()?;
    }
    VerifyingKey::from_bytes(&key).ok()
}

fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Only whole versions are released.
fn number(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    parts?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(number("0.10.0") > number("0.9.9"));
        assert!(number("1.0.0") > number("0.99.99"));
        for wrong in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1.2.3-beta", "-1.0.0"] {
            assert_eq!(number(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_key_of_the_application_can_be_read() {
        assert!(read_key(KEY.trim()).is_some());
        assert!(read_key("00").is_none());
    }
}
