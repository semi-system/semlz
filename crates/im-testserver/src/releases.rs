//! Plays the place where newer versions of the application are.

use ed25519_dalek::{Signer, SigningKey};
use im_update::Updates;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::TestServer;

fn key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

impl TestServer {
    /// Looks for newer versions here instead of where the real ones are.
    pub fn updates(&self) -> Updates {
        let latest = self.url().join("files/latest").expect("an address");
        Updates::for_tests(latest, key().verifying_key().to_bytes())
    }

    /// Publishes a version with one signed file.
    pub fn publish(&self, version: &str, name: &str, bytes: &[u8]) {
        let sum = Sha256::digest(bytes);
        let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
        let sums = format!("{sum}  {name}\n").into_bytes();
        let signature = key().sign(&sums).to_bytes().to_vec();
        let mut assets = Vec::new();
        for (name, bytes) in [
            ("SHA256SUMS", sums),
            ("SHA256SUMS.sig", signature),
            (name, bytes.to_vec()),
        ] {
            let size = bytes.len();
            let url = self.put_file(name, bytes);
            assets.push(json!({"name": name, "size": size, "browser_download_url": url}));
        }
        let release = json!({"tag_name": format!("v{version}"), "body": "", "html_url": "https://github.com/", "assets": assets});
        self.put_file("latest", release.to_string().into_bytes());
    }
}
