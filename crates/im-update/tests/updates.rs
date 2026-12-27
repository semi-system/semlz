use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{OriginalUri, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use ed25519_dalek::{Signer, SigningKey};
use im_model::ErrorCode;
use im_update::Updates;
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use url::Url;

const PACKAGE: &str = "Semlz-0.2.0-windows-x86_64-setup.exe";
const ENDING: &str = "-windows-x86_64-setup.exe";

type Files = Arc<Mutex<HashMap<String, Vec<u8>>>>;

/// Plays the place where releases are.
struct Shelf {
    url: Url,
    files: Files,
    key: SigningKey,
}

async fn serve(State(files): State<Files>, OriginalUri(uri): OriginalUri) -> impl IntoResponse {
    let files = files.lock().unwrap();
    files.get(uri.path()).cloned().ok_or(StatusCode::NOT_FOUND)
}

impl Shelf {
    async fn new() -> Self {
        let files = Files::default();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let app = Router::new().fallback(serve).with_state(files.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            url,
            files,
            key: SigningKey::from_bytes(&[7; 32]),
        }
    }

    fn put(&self, name: &str, bytes: &[u8]) {
        self.files
            .lock()
            .unwrap()
            .insert(format!("/{name}"), bytes.to_vec());
    }

    /// As the workflow does it.
    fn release(&self, tag: &str, package: &str, bytes: &[u8]) {
        let sum = Sha256::digest(bytes);
        let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
        let sums = format!("{}  other.txt\n{sum}  {package}\n", "0".repeat(64));
        self.put(package, bytes);
        self.put("SHA256SUMS", sums.as_bytes());
        self.put("SHA256SUMS.sig", &self.key.sign(sums.as_bytes()).to_bytes());
        let asset = |name: &str, size: usize| json!({"name": name, "size": size, "browser_download_url": self.url.join(name).unwrap()});
        let release = json!({"tag_name": tag, "body": "Có gì mới", "html_url": "https://github.com/x", "assets": [
            asset("SHA256SUMS", 1), asset("SHA256SUMS.sig", 64), asset(package, bytes.len())]});
        self.put("latest", release.to_string().as_bytes());
    }

    fn updates(&self) -> Updates {
        let latest = self.url.join("latest").unwrap();
        Updates::for_tests(latest, self.key.verifying_key().to_bytes())
    }
}

#[tokio::test]
async fn only_newer_versions_are_reported() {
    let shelf = Shelf::new().await;
    let updates = shelf.updates();
    assert_eq!(
        updates.look("0.1.0").await,
        Ok(None),
        "nothing was released yet"
    );
    shelf.release("v0.2.0", PACKAGE, b"new");
    let release = updates.look("0.1.0").await.unwrap().unwrap();
    assert_eq!((&*release.version, &*release.notes), ("0.2.0", "Có gì mới"));
    for current in ["0.2.0", "0.10.0", "1.0.0"] {
        assert_eq!(updates.look(current).await, Ok(None), "{current}");
    }
    shelf.put("latest", b"<html>");
    assert_eq!(updates.look("0.1.0").await, Err(ErrorCode::Internal));
}

#[tokio::test]
async fn a_signed_package_is_fetched() {
    let shelf = Shelf::new().await;
    shelf.release("v0.2.0", PACKAGE, b"the installer");
    let updates = shelf.updates();
    let release = updates.look("0.1.0").await.unwrap().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let mut last = (0, 0);
    let path = updates
        .download(&release, ENDING, folder.path(), |done, all| {
            last = (done, all)
        })
        .await
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"the installer");
    assert_eq!(
        (path.file_name().unwrap(), last),
        (PACKAGE.as_ref(), (13, 13))
    );
    let other = updates.download(&release, "_amd64.deb", folder.path(), |_, _| {});
    assert_eq!(other.await, Err(ErrorCode::NotFound));
}

#[tokio::test]
async fn nothing_that_was_tampered_with_is_handed_over() {
    let refuse = async |what: &str, spoil: &dyn Fn(&Shelf)| {
        let shelf = Shelf::new().await;
        shelf.release("v0.2.0", PACKAGE, b"the installer");
        spoil(&shelf);
        let updates = shelf.updates();
        let release = updates.look("0.1.0").await.unwrap().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let fetched = updates.download(&release, ENDING, folder.path(), |_, _| {});
        assert_eq!(fetched.await, Err(ErrorCode::Rejected), "{what}");
        assert_eq!(folder.path().read_dir().unwrap().count(), 0, "{what}");
    };
    refuse("another package", &|shelf| {
        shelf.put(PACKAGE, b"the instaLler")
    })
    .await;
    refuse("a longer package", &|shelf| {
        shelf.put(PACKAGE, b"the installer and more")
    })
    .await;
    refuse("another list", &|shelf| {
        let sums = format!("{}  {PACKAGE}\n", "0".repeat(64));
        shelf.put("SHA256SUMS", sums.as_bytes());
    })
    .await;
    refuse("a list that someone else has signed", &|shelf| {
        let sums = shelf.files.lock().unwrap()["/SHA256SUMS"].clone();
        let other = SigningKey::from_bytes(&[8; 32]);
        shelf.put("SHA256SUMS.sig", &other.sign(&sums).to_bytes());
    })
    .await;
    refuse("no signature", &|shelf| shelf.put("SHA256SUMS.sig", b"")).await;
}

#[tokio::test]
async fn an_older_release_cannot_be_passed_off_as_a_new_one() {
    let shelf = Shelf::new().await;
    // Everything in it is signed, but it is the installer of another version.
    shelf.release("v0.3.0", PACKAGE, b"the installer");
    let updates = shelf.updates();
    let release = updates.look("0.2.0").await.unwrap().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let fetched = updates.download(&release, ENDING, folder.path(), |_, _| {});
    assert_eq!(fetched.await, Err(ErrorCode::NotFound));
}
