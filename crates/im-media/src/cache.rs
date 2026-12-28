use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use sha2::{Digest, Sha256};

const HEADER: &[u8] = b"SMC1";
const NONCE_LEN: usize = 24;

/// What was fetched before, sealed on disk. The least recently used goes when space runs out.
pub struct MediaCache {
    folder: PathBuf,
    cipher: XChaCha20Poly1305,
    /// Makes the names of files say nothing about the addresses.
    salt: [u8; 32],
    /// In bytes. May be shared with others, and may change.
    limit: Arc<AtomicU64>,
    /// How much there is, or `None` before the first look.
    used: Mutex<Option<u64>>,
}

impl MediaCache {
    /// Creates the folder when something is stored first.
    pub fn new(folder: &Path, key: &[u8; 32], limit: Arc<AtomicU64>) -> Self {
        Self {
            folder: folder.into(),
            cipher: XChaCha20Poly1305::new(key.into()),
            salt: Sha256::new()
                .chain_update(b"names")
                .chain_update(key)
                .finalize()
                .into(),
            limit,
            used: Mutex::new(None),
        }
    }

    pub fn get(&self, address: &str) -> Option<Vec<u8>> {
        let path = self.path(address);
        let bytes = fs::read(&path).ok()?;
        let opened = self.open(address, &bytes);
        if opened.is_none() {
            // Cut short or damaged. It can be fetched again.
            let _ = fs::remove_file(&path);
            *self.used() = None;
            return None;
        }
        if let Ok(file) = File::options().append(true).open(&path) {
            let _ = file.set_modified(SystemTime::now());
        }
        opened
    }

    pub fn put(&self, address: &str, bytes: &[u8]) -> io::Result<()> {
        let mut nonce = [0; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| io::ErrorKind::Other)?;
        let payload = Payload {
            msg: bytes,
            aad: address.as_bytes(),
        };
        let sealed = self.cipher.encrypt(XNonce::from_slice(&nonce), payload);
        let sealed = [HEADER, &nonce, &sealed.map_err(|_| io::ErrorKind::Other)?].concat();
        fs::create_dir_all(&self.folder)?;
        // Under another name first, so that nobody finds half a file.
        let path = self.path(address);
        let temporary = path.with_extension(format!(
            "{:x}",
            u32::from_le_bytes([nonce[0], nonce[1], nonce[2], nonce[3]])
        ));
        let before = fs::metadata(&path).map_or(0, |data| data.len());
        fs::write(&temporary, &sealed)
            .and_then(|()| fs::rename(&temporary, &path))
            .inspect_err(|_| drop(fs::remove_file(&temporary)))?;
        let mut used = self.used();
        let total = match *used {
            Some(total) => (total + sealed.len() as u64).saturating_sub(before),
            None => self.list().iter().map(|entry| entry.size).sum(),
        };
        *used = Some(if total > self.limit.load(Relaxed) {
            self.make_room(Some(&path))
        } else {
            total
        });
        Ok(())
    }

    /// After the limit has become lower.
    pub fn trim(&self) {
        if self.size() > self.limit.load(Relaxed) {
            let left = self.make_room(None);
            *self.used() = Some(left);
        }
    }

    /// How much is stored, in bytes.
    pub fn size(&self) -> u64 {
        *self
            .used()
            .get_or_insert_with(|| self.list().iter().map(|entry| entry.size).sum())
    }

    pub fn clear(&self) {
        for entry in self.list() {
            let _ = fs::remove_file(entry.path);
        }
        *self.used() = None;
    }

    fn open(&self, address: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        let (nonce, msg) = bytes.strip_prefix(HEADER)?.split_at_checked(NONCE_LEN)?;
        let aad = address.as_bytes();
        self.cipher
            .decrypt(XNonce::from_slice(nonce), Payload { msg, aad })
            .ok()
    }

    /// Removes the oldest until a tenth is free, but never `keep`. Returns what is left.
    fn make_room(&self, keep: Option<&Path>) -> u64 {
        let mut entries = self.list();
        entries.sort_by_key(|entry| entry.modified);
        let mut total: u64 = entries.iter().map(|entry| entry.size).sum();
        for entry in entries {
            if total <= self.limit.load(Relaxed) / 10 * 9 {
                break;
            }
            if Some(&*entry.path) != keep && fs::remove_file(&entry.path).is_ok() {
                total -= entry.size;
            }
        }
        total
    }

    fn list(&self) -> Vec<Entry> {
        let Ok(folder) = fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let entries = folder.flatten().filter_map(|entry| {
            let data = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            Some(Entry {
                path: entry.path(),
                size: data.len(),
                modified: data.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            })
        });
        entries.collect()
    }

    fn path(&self, address: &str) -> PathBuf {
        let hash = Sha256::new()
            .chain_update(self.salt)
            .chain_update(address)
            .finalize();
        let name: String = hash[..16]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.folder.join(name)
    }

    fn used(&self) -> std::sync::MutexGuard<'_, Option<u64>> {
        self.used
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

struct Entry {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
}
