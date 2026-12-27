//! OpenH264 is fetched once, and only the right file is kept.

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use axum::Router;
use bzip2::Compression;
use bzip2::read::BzEncoder;
use im_model::ErrorCode;
use im_update::OpenH264File;
use tokio::net::TcpListener;
use url::Url;

const CONTENT: &[u8] = b"a library that makes H.264";

fn packed(content: &[u8]) -> Vec<u8> {
    let mut packed = Vec::new();
    BzEncoder::new(content, Compression::best())
        .read_to_end(&mut packed)
        .unwrap();
    packed
}

/// Gives this to whoever asks, and counts them.
async fn serve(bytes: Vec<u8>) -> (Url, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/file.bz2", listener.local_addr().unwrap());
    let count = asked.clone();
    let app = Router::new().fallback(move || {
        count.fetch_add(1, SeqCst);
        let bytes = bytes.clone();
        async move { bytes }
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url.parse().unwrap(), asked)
}

#[tokio::test]
async fn it_is_fetched_once_and_again_if_somebody_has_changed_it() {
    let folder = tempfile::tempdir().unwrap();
    let here = folder.path().join("codec");
    let (url, asked) = serve(packed(CONTENT)).await;
    let file = OpenH264File::for_tests(url, "library.so", CONTENT);
    assert_eq!(file.find(&here), None);
    let path = file.get(&here).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), CONTENT);
    assert_eq!(file.get(&here).await.unwrap(), path);
    assert_eq!(asked.load(SeqCst), 1);
    std::fs::write(&path, "something else").unwrap();
    assert_eq!(file.find(&here), None);
    file.get(&here).await.unwrap();
    assert_eq!((asked.load(SeqCst), file.find(&here)), (2, Some(path)));
    assert_eq!(std::fs::read_dir(&here).unwrap().count(), 1);
}

#[tokio::test]
async fn nothing_else_is_ever_kept() {
    let folder = tempfile::tempdir().unwrap();
    let larger = [CONTENT, b"!"].concat();
    let bomb = vec![0; 20 << 20];
    for wrong in [
        packed(b"another one"),
        packed(&larger),
        CONTENT.to_vec(),
        vec![],
        packed(&bomb),
    ] {
        let (url, _) = serve(wrong).await;
        let file = OpenH264File::for_tests(url, "library.so", CONTENT);
        assert_eq!(file.get(folder.path()).await, Err(ErrorCode::Rejected));
    }
    let nobody = Url::parse("http://127.0.0.1:9/file.bz2").unwrap();
    let file = OpenH264File::for_tests(nobody, "library.so", CONTENT);
    assert_eq!(file.get(folder.path()).await, Err(ErrorCode::Network));
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
}
