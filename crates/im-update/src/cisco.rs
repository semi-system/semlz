//! Fetches OpenH264, which makes our own picture in a call into H.264, in the file that Cisco has built. Cisco pays
//! for the patents only if that file reaches the computer of the person by itself, so it is never part of a package.
//! Nobody has to do anything for it: whoever switches the camera on gets it.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bzip2::read::BzDecoder;
use im_model::ErrorCode;
use reqwest::{Client, redirect};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::time::timeout;
use url::Url;

use crate::hexadecimal;

/// Also read by `tools/fetch_openh264.py`, which gives the same files to the tests.
const LIST: &str = include_str!("../../../packaging/openh264.json");
const LARGEST: usize = 8 << 20;
const PATIENCE: Duration = Duration::from_secs(60);

/// The file for this system. It is known by its checksum, so it does not matter who is in between.
#[derive(Clone)]
pub struct OpenH264File {
    client: Client,
    packed: Url,
    name: String,
    size: usize,
    sum: String,
}

impl OpenH264File {
    /// `None` if Cisco has none for this kind of computer.
    ///
    /// # Panics
    /// If the system's TLS certificates cannot be loaded.
    pub fn of_cisco() -> Option<Self> {
        let list: Value = serde_json::from_str(LIST).ok()?;
        let system = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
        let entry = &list["files"][system];
        let name = entry["name"].as_str()?;
        let from = Url::parse(list["from"].as_str()?).ok()?;
        Some(Self::with(
            from.join(&format!("{name}.bz2")).ok()?,
            name,
            usize::try_from(entry["size"].as_u64()?).ok()?,
            entry["sha256"].as_str()?,
            true,
        ))
    }

    fn with(packed: Url, name: &str, size: usize, sum: &str, https_only: bool) -> Self {
        // It says nothing about who asks.
        let client = Client::builder()
            .connect_timeout(PATIENCE)
            .https_only(https_only)
            .redirect(redirect::Policy::none())
            .build()
            .expect("TLS could not be set up");
        Self {
            client,
            packed,
            name: name.into(),
            size,
            sum: sum.into(),
        }
    }

    /// Another place and another file.
    #[doc(hidden)]
    pub fn for_tests(packed: Url, name: &str, content: &[u8]) -> Self {
        let sum = hexadecimal(&Sha256::digest(content));
        Self::with(packed, name, content.len(), &sum, false)
    }

    /// Where it is, if it is there and nobody has changed it.
    pub fn find(&self, folder: &Path) -> Option<PathBuf> {
        let path = folder.join(&self.name);
        let content = std::fs::read(&path).ok()?;
        self.is_right(&content).then_some(path)
    }

    /// Finds it or fetches it.
    pub async fn get(&self, folder: &Path) -> Result<PathBuf, ErrorCode> {
        if let Some(path) = self.find(folder) {
            return Ok(path);
        }
        let packed = timeout(PATIENCE, self.fetch()).await;
        let packed = packed.map_err(|_| ErrorCode::Timeout)??;
        let mut content = Vec::with_capacity(self.size);
        // One byte more than it should have tells as much as all of them.
        let most = self.size as u64 + 1;
        let unpacked = BzDecoder::new(&packed[..])
            .take(most)
            .read_to_end(&mut content);
        if unpacked.is_err() || !self.is_right(&content) {
            log::warn!("OpenH264 is not the file that was expected");
            return Err(ErrorCode::Rejected);
        }
        let path = folder.join(&self.name);
        let part = folder.join(format!("{}.part", self.name));
        let kept = std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(&part, &content))
            .and_then(|()| std::fs::rename(&part, &path));
        kept.map_err(|_| ErrorCode::Unavailable)?;
        log::info!("OpenH264 was fetched");
        Ok(path)
    }

    async fn fetch(&self) -> Result<Vec<u8>, ErrorCode> {
        let answer = self.client.get(self.packed.clone()).send().await;
        let mut answer = answer.map_err(|_| ErrorCode::Network)?;
        if answer.status().as_u16() != 200 {
            return Err(ErrorCode::NotFound);
        }
        let mut packed = Vec::new();
        while let Some(piece) = answer.chunk().await.map_err(|_| ErrorCode::Network)? {
            packed.extend_from_slice(&piece);
            if packed.len() > LARGEST {
                return Err(ErrorCode::Rejected);
            }
        }
        Ok(packed)
    }

    fn is_right(&self, content: &[u8]) -> bool {
        content.len() == self.size && hexadecimal(&Sha256::digest(content)) == self.sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_system_that_we_build_for_has_a_file() {
        let list: Value = serde_json::from_str(LIST).unwrap();
        for system in ["x86_64-windows", "x86_64-linux", "aarch64-macos"] {
            assert_eq!(list["files"][system]["sha256"].as_str().unwrap().len(), 64);
        }
        assert!(OpenH264File::of_cisco().is_some());
    }
}
