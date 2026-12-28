//! Plays the place where newer versions of the application are.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::header::LOCATION;
use axum::response::{IntoResponse, Response};
use ed25519_dalek::{Signer, SigningKey};
use im_update::{OpenH264File, Updates};
use sha2::{Digest, Sha256};

use crate::{Shared, TestServer};

fn key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

impl TestServer {
    /// Gives Cisco's own file, as `tools/fetch_openh264.py` has fetched it, to whoever asks this server for it.
    ///
    /// # Panics
    /// If it has not been fetched.
    pub fn openh264(&self) -> OpenH264File {
        let system = format!("{}_{}", std::env::consts::ARCH, std::env::consts::OS);
        let name = format!("OPENH264_{}", system.to_uppercase());
        let file = std::env::var_os(&name).unwrap_or_else(|| {
            panic!("{name} is not set: eval \"$(python3 tools/fetch_openh264.py)\"")
        });
        let content = std::fs::read(file).expect("the file that was fetched");
        let mut packed = Vec::new();
        let mut packer = bzip2::read::BzEncoder::new(&content[..], bzip2::Compression::fast());
        std::io::Read::read_to_end(&mut packer, &mut packed).expect("room in memory");
        let url = self.put_file("openh264.bz2", packed);
        // Without an ending Windows would look for another file.
        OpenH264File::for_tests(url.parse().expect("an address"), "openh264.dll", &content)
    }

    /// Looks for newer versions here instead of where the real ones are.
    pub fn updates(&self) -> Updates {
        let releases = self.url().join("releases/").expect("an address");
        Updates::for_tests(releases, key().verifying_key().to_bytes())
    }

    /// Publishes a version with one signed file.
    pub fn publish(&self, version: &str, name: &str, bytes: &[u8]) {
        let sum = Sha256::digest(bytes);
        let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
        let sums = format!("{sum}  {name}\n").into_bytes();
        let signature = key().sign(&sums).to_bytes().to_vec();
        let folder = format!("release-v{version}-");
        for (name, bytes) in [
            ("SHA256SUMS", sums),
            ("SHA256SUMS.sig", signature),
            (name, bytes.to_vec()),
        ] {
            self.put_file(&format!("{folder}{name}"), bytes);
        }
        self.put_file("latest", format!("tag/v{version}").into_bytes());
    }
}

/// Sends whoever asks to the page of the newest one.
pub(crate) async fn latest(State(shared): State<Arc<Shared>>) -> Response {
    let place = shared.lock().files.get("latest").cloned();
    let Some(place) = place.and_then(|place| String::from_utf8(place).ok()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (StatusCode::FOUND, [(LOCATION, place)]).into_response()
}

pub(crate) async fn package(
    State(shared): State<Arc<Shared>>,
    Path((tag, name)): Path<(String, String)>,
) -> Response {
    let file = shared
        .lock()
        .files
        .get(&format!("release-{tag}-{name}"))
        .cloned();
    file.map_or_else(
        || StatusCode::NOT_FOUND.into_response(),
        IntoResponse::into_response,
    )
}
