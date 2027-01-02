use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use im_crypto::attached::{open_file, take_apart};
use im_media::{Frame, MediaCache, Picture, decode, free_path};
use im_model::{AccountId, ErrorCode};
use im_transport::{HttpClient, NetError};
use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;
use url::Url;

use crate::reel::{FilmReel, Offer};

/// How many bytes of pictures each account may keep, unless somebody chooses otherwise.
const CACHE_LIMIT: u64 = 500 << 20;
/// Pictures are held in memory as a whole, so there has to be an end.
const PICTURE_LIMIT: usize = 40 << 20;

/// Films that a server only gives as a whole are held in memory as well, but one at a time. Longer ones can be saved.
pub(crate) const FILM_LIMIT: usize = 120 << 20;

/// Begins the address of a recording of our own that is still being sent. It is only on this
/// machine, encrypted among the pictures.
pub(crate) const RECORDING: &str = "recording";

/// How a film is watched.
pub(crate) enum Show {
    Whole(Vec<u8>),
    /// While it is fetched.
    InParts(Arc<FilmReel>),
}

/// Shared by all accounts, so that many pictures at once do not take the whole computer.
pub(crate) struct Gates {
    fetching: Semaphore,
    decoding: Semaphore,
    room: Arc<AtomicU64>,
    /// The accounts whose pictures are fetched as soon as they arrive.
    ahead: Mutex<HashSet<AccountId>>,
    /// So that those wait which nobody looks at.
    in_advance: Semaphore,
}

impl Default for Gates {
    fn default() -> Self {
        Self {
            fetching: Semaphore::new(4),
            decoding: Semaphore::new(2),
            room: Arc::new(AtomicU64::new(CACHE_LIMIT)),
            ahead: Mutex::default(),
            in_advance: Semaphore::new(2),
        }
    }
}

impl Gates {
    /// Tells whether that is less than before. Then accounts that are open need [`Media::trim`].
    pub(crate) fn limit(&self, bytes: u64) -> bool {
        self.room.swap(bytes, Relaxed) > bytes
    }

    pub(crate) fn fetch_ahead(&self, account: &AccountId, ahead: bool) {
        let mut all = self.ahead.lock().unwrap_or_else(PoisonError::into_inner);
        if ahead {
            all.insert(*account);
        } else {
            all.remove(account);
        }
    }

    pub(crate) fn is_ahead(&self, account: &AccountId) -> bool {
        let all = self.ahead.lock().unwrap_or_else(PoisonError::into_inner);
        all.contains(account)
    }
}

/// The pictures and files of one account.
pub(crate) struct Media {
    cache: MediaCache,
    http: HttpClient,
    gates: Arc<Gates>,
    /// One lock per address that is being fetched, so that nothing is fetched twice at a time.
    busy: Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>,
}

impl Media {
    pub(crate) fn new(folder: &Path, key: &[u8; 32], http: HttpClient, gates: Arc<Gates>) -> Self {
        Self {
            cache: MediaCache::new(&folder.join("media"), key, gates.room.clone()),
            http,
            gates,
            busy: Mutex::default(),
        }
    }

    pub(crate) async fn picture(
        self: Arc<Self>,
        address: String,
        frame: Frame,
    ) -> Result<Picture, ErrorCode> {
        let bytes = self.clone().bytes(address).await?;
        let _turn = self.gates.decoding.acquire().await;
        let decoded = spawn_blocking(move || decode(&bytes, frame)).await;
        decoded
            .map_err(|_| ErrorCode::Internal)?
            .map_err(|_| ErrorCode::Rejected)
    }

    /// Keeps something of our own as if it had been fetched.
    pub(crate) async fn keep(
        self: Arc<Self>,
        address: String,
        bytes: Vec<u8>,
    ) -> Result<(), ErrorCode> {
        let kept = spawn_blocking(move || self.cache.put(&address, &bytes)).await;
        kept.ok().and_then(Result::ok).ok_or(ErrorCode::Internal)
    }

    /// Fetches these for later. Who sent them may recall them before anybody looks.
    pub(crate) fn fetch_ahead(self: &Arc<Self>, addresses: Vec<String>) {
        let media = self.clone();
        tokio::spawn(async move {
            for address in addresses {
                let _turn = media.gates.in_advance.acquire().await;
                // Whoever looks at it later finds out what is wrong.
                let _ = media.clone().bytes(address).await;
            }
        });
    }

    /// What is at the address, from this machine if it was fetched before.
    pub(crate) async fn bytes(self: Arc<Self>, address: String) -> Result<Vec<u8>, ErrorCode> {
        self.fetch(address, PICTURE_LIMIT, |_, _| {}).await
    }

    /// Begins with a film. What is not here yet is fetched while somebody watches, and kept if all of it was needed.
    pub(crate) async fn show(
        self: Arc<Self>,
        address: String,
        progress: impl FnMut(u64, u64) + Send,
    ) -> Result<Show, ErrorCode> {
        let url = Url::parse(&address).map_err(|_| ErrorCode::NotFound)?;
        // One that is sealed can only be opened as a whole.
        if matches!(url.scheme(), "http" | "https") && take_apart(&address).is_none() {
            let (media, name) = (self.clone(), address.clone());
            let kept = spawn_blocking(move || media.cache.get(&name)).await;
            if let Ok(Some(bytes)) = kept {
                return Ok(Show::Whole(bytes));
            }
            if let Offer::InParts(reel) = FilmReel::begin(&self.http, &url).await? {
                let fetched = reel.clone().fetch(self.http.clone(), url);
                tokio::spawn(async move {
                    if let Some(bytes) = fetched.await {
                        let _ = spawn_blocking(move || self.cache.put(&address, &bytes)).await;
                    }
                });
                return Ok(Show::InParts(reel));
            }
        }
        self.film(address, progress).await.map(Show::Whole)
    }

    /// `progress` hears how much there is so far, and how much there will be, or 0.
    async fn film(
        self: Arc<Self>,
        address: String,
        progress: impl FnMut(u64, u64) + Send,
    ) -> Result<Vec<u8>, ErrorCode> {
        self.fetch(address, FILM_LIMIT, progress).await
    }

    async fn fetch(
        self: Arc<Self>,
        address: String,
        limit: usize,
        mut progress: impl FnMut(u64, u64) + Send,
    ) -> Result<Vec<u8>, ErrorCode> {
        let sealed = take_apart(&address);
        let key = sealed.map(|(_, key)| key.to_owned());
        let url = Url::parse(sealed.map_or(&*address, |(address, _)| address))
            .map_err(|_| ErrorCode::NotFound)?;
        if url.scheme() == "file" {
            // One of our own that is still being sent. Addresses from others are never like this.
            let path = url.to_file_path().map_err(|()| ErrorCode::NotFound)?;
            let read = spawn_blocking(move || std::fs::read(path)).await;
            return read.ok().and_then(Result::ok).ok_or(ErrorCode::NotFound);
        }
        let lock = {
            let mut busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
            busy.retain(|_, lock| lock.strong_count() > 0);
            let known = busy.get(&address).and_then(Weak::upgrade);
            known.unwrap_or_else(|| {
                let lock = Arc::default();
                busy.insert(address.clone(), Arc::downgrade(&lock));
                lock
            })
        };
        let _only = lock.lock().await;
        let (media, name) = (self.clone(), address.clone());
        let stored = spawn_blocking(move || media.cache.get(&name)).await;
        if let Ok(Some(bytes)) = stored {
            return Ok(bytes);
        }
        if url.scheme() == RECORDING {
            return Err(ErrorCode::NotFound);
        }
        let _turn = self.gates.fetching.acquire().await;
        let mut bytes = Vec::new();
        let status = self.http.download(url, |piece, size| {
            bytes.extend_from_slice(piece);
            progress(bytes.len() as u64, size.unwrap_or(0));
            bytes.len() <= limit
        });
        outcome(status.await)?;
        let media = self.clone();
        let stored = spawn_blocking(move || {
            if let Some(key) = key {
                open_file(&mut bytes, &key).map_err(|_| ErrorCode::Rejected)?;
            }
            if media.cache.put(&address, &bytes).is_err() {
                log::info!("a picture could not be kept");
            }
            Ok(bytes)
        });
        stored.await.map_err(|_| ErrorCode::Internal)?
    }

    /// How many bytes are kept on this machine.
    pub(crate) async fn size(self: Arc<Self>) -> u64 {
        let size = spawn_blocking(move || self.cache.size()).await;
        size.unwrap_or(0)
    }

    pub(crate) async fn trim(self: Arc<Self>) {
        let _ = spawn_blocking(move || self.cache.trim()).await;
    }

    /// Everything can be fetched again.
    pub(crate) async fn clear(self: Arc<Self>) {
        let _ = spawn_blocking(move || self.cache.clear()).await;
    }

    /// Writes the file at the address into a folder, under its name or a similar one that is
    /// free. `progress` hears how much there is so far, and how much there will be, or 0.
    pub(crate) async fn save(
        self: Arc<Self>,
        address: &str,
        folder: &Path,
        name: &str,
        mut progress: impl FnMut(u64, u64) + Send,
    ) -> Result<PathBuf, ErrorCode> {
        let url = Url::parse(address).map_err(|_| ErrorCode::NotFound)?;
        std::fs::create_dir_all(folder).map_err(|_| ErrorCode::Unavailable)?;
        let unfinished = Unfinished::create(folder, name).ok_or(ErrorCode::Unavailable)?;
        if take_apart(address).is_some() {
            let bytes = self.film(address.to_owned(), progress).await?;
            let written = (&unfinished.file).write_all(&bytes);
            written.map_err(|_| ErrorCode::Unavailable)?;
            return unfinished
                .finish(folder, name)
                .ok_or(ErrorCode::Unavailable);
        }
        let mut file = &unfinished.file;
        let (mut done, mut full) = (0, false);
        let status = self.http.download(url, |piece, size| {
            done += piece.len() as u64;
            full = file.write_all(piece).is_err();
            progress(done, size.unwrap_or(0));
            !full
        });
        let status = status.await;
        if full {
            return Err(ErrorCode::Unavailable);
        }
        outcome(status)?;
        unfinished
            .finish(folder, name)
            .ok_or(ErrorCode::Unavailable)
    }
}

pub(crate) fn outcome(status: Result<u16, NetError>) -> Result<(), ErrorCode> {
    match status {
        Ok(200) => Ok(()),
        Ok(404 | 410) => Err(ErrorCode::NotFound),
        Ok(_) | Err(NetError::BlockedHost | NetError::TooLarge) => Err(ErrorCode::Rejected),
        Err(NetError::Offline | NetError::NoReply) => Err(ErrorCode::Network),
    }
}

/// A file that is still being written. It goes away unless it is finished.
struct Unfinished {
    path: PathBuf,
    file: File,
}

impl Unfinished {
    fn create(folder: &Path, name: &str) -> Option<Self> {
        let path = free_path(folder, &format!("{name}.part"));
        let file = File::options()
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        Some(Self { path, file })
    }

    fn finish(self, folder: &Path, name: &str) -> Option<PathBuf> {
        self.file.sync_all().ok()?;
        let target = free_path(folder, name);
        std::fs::rename(&self.path, &target).ok()?;
        #[cfg(windows)]
        mark_as_foreign(&target);
        Some(target)
    }
}

/// As browsers do it. Windows then asks before it runs a program, and Office keeps what a document contains from running.
/// Drives that cannot hold the mark go without it.
#[cfg(windows)]
fn mark_as_foreign(file: &Path) {
    let mut mark = file.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        // After a success nothing has this name any more.
        let _ = std::fs::remove_file(&self.path);
    }
}
