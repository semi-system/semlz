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
use reqwest::{Client, Response, redirect};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::time::timeout;
use url::Url;

pub use cisco::OpenH264File;

/// The public half of the key that signs releases, in hexadecimal digits.
const KEY: &str = include_str!("../../../packaging/update.pub");
const LATEST: &str = "https://api.github.com/repos/semi-system/semlz/releases/latest";
const SUMS: &str = "SHA256SUMS";
const SIGNATURE: &str = "SHA256SUMS.sig";
const LARGEST_PACKAGE: u64 = 400 << 20;
const LARGEST_TEXT: u64 = 1 << 20;
const PATIENCE: Duration = Duration::from_secs(30);

/// A version that is newer than the one that asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// What is new, in the form of Markdown.
    pub notes: String,
    pub page: String,
    files: Vec<File>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct File {
    name: String,
    url: Url,
    size: u64,
}

/// Where releases are, and who has to have signed them.
#[derive(Clone)]
pub struct Updates {
    client: Client,
    latest: Url,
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
        let latest = Url::parse(LATEST).expect("a constant address");
        let key = read_key(KEY.trim()).expect("a constant key");
        Self::with(name, latest, key, false)
    }

    fn with(name: &str, latest: Url, key: VerifyingKey, loopback: bool) -> Self {
        let client = Client::builder()
            .user_agent(name)
            .connect_timeout(PATIENCE)
            .https_only(!loopback)
            .redirect(redirect::Policy::limited(5))
            .build()
            .expect("TLS could not be set up");
        Self {
            client,
            latest,
            key,
            loopback,
        }
    }

    /// Another place and another key.
    #[doc(hidden)]
    pub fn for_tests(latest: Url, key: [u8; 32]) -> Self {
        let key = VerifyingKey::from_bytes(&key).expect("a key");
        Self::with("Tests", latest, key, true)
    }

    /// `None` if there is nothing newer than `current`.
    pub async fn look(&self, current: &str) -> Result<Option<Release>, ErrorCode> {
        let bytes = self.fetch(&self.latest, LARGEST_TEXT).await;
        let bytes = match bytes {
            Err(ErrorCode::NotFound) => return Ok(None), // Nothing has been released yet.
            bytes => bytes?,
        };
        let release: Value = serde_json::from_slice(&bytes).map_err(|_| ErrorCode::Internal)?;
        let text = |name: &str| release[name].as_str().unwrap_or_default().to_owned();
        let tag = text("tag_name");
        let version = tag.strip_prefix('v').unwrap_or(&tag).to_owned();
        let newer =
            number(&version).ok_or(ErrorCode::Internal)? > number(current).unwrap_or_default();
        if !newer {
            return Ok(None);
        }
        let assets = release["assets"].as_array().into_iter().flatten();
        let files = assets.filter_map(|asset| {
            Some(File {
                name: asset["name"].as_str()?.to_owned(),
                url: asset["browser_download_url"].as_str()?.parse().ok()?,
                size: asset["size"].as_u64()?,
            })
        });
        log::info!("version {version} is there");
        Ok(Some(Release {
            files: files.collect(),
            notes: text("body"),
            page: text("html_url"),
            version,
        }))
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
        let find = |what: &dyn Fn(&str) -> bool| {
            let found = release.files.iter().find(|file| what(&file.name));
            found.ok_or(ErrorCode::NotFound)
        };
        let sums = self.fetch(&find(&|name| name == SUMS)?.url, LARGEST_TEXT);
        let sums = sums.await?;
        let signature = self.fetch(&find(&|name| name == SIGNATURE)?.url, LARGEST_TEXT);
        let signature =
            Signature::from_slice(&signature.await?).map_err(|_| refused("its form"))?;
        self.key
            .verify_strict(&sums, &signature)
            .map_err(|_| refused("its signature"))?;
        let sums = String::from_utf8(sums).map_err(|_| refused("its list"))?;
        // An older release was signed as well, so the name has to fit the version that was promised.
        let version = format!("-{}-", release.version);
        let wanted = |name: &str| name.ends_with(ending) && name.contains(&version);
        let package = find(&wanted)?;
        let expected = sums
            .lines()
            .filter_map(|line| line.split_once("  "))
            .find(|(_, name)| *name == package.name)
            .map(|(sum, _)| sum)
            .ok_or_else(|| refused("its list"))?;
        if package.size > LARGEST_PACKAGE || package.name.contains(['/', '\\']) {
            return Err(refused("its package"));
        }
        std::fs::create_dir_all(folder).map_err(|_| ErrorCode::Unavailable)?;
        let path = folder.join(&package.name);
        let mut response = self.ask(&package.url).await?;
        let (mut hash, mut done) = (Sha256::new(), 0);
        let mut file = std::fs::File::create(&path).map_err(|_| ErrorCode::Unavailable)?;
        while let Some(piece) = next(&mut response).await? {
            done += piece.len() as u64;
            if done > package.size {
                break;
            }
            hash.update(&piece);
            file.write_all(&piece).map_err(|_| ErrorCode::Unavailable)?;
            progress(done, package.size);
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
        let known = host == "github.com" || host == "api.github.com";
        if !known && !self.loopback {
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
