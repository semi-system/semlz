use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use log::{LevelFilter, Log, Metadata, Record};

const DAY_S: u64 = 24 * 3600;

/// How much is kept at most. Whichever of both is reached first counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogLimits {
    pub days: u32,
    pub megabytes: u32,
}

impl Default for LogLimits {
    fn default() -> Self {
        Self {
            days: 14,
            megabytes: 2,
        }
    }
}

/// A file is put aside once it has half of what is kept, and the one before it goes. So there are never more than
/// two, and both together stay within the limits.
impl LogLimits {
    fn largest(self) -> u64 {
        u64::from(self.megabytes.clamp(1, 1000)) * 1024 * 1024 / 2
    }

    fn oldest_s(self) -> u64 {
        u64::from(self.days.clamp(1, 3650)) * DAY_S / 2
    }
}

/// The one of this process, if there is one.
static KEPT: OnceLock<Mutex<Book>> = OnceLock::new();

/// Writes what our own modules report to a file. They report addresses without parameters,
/// status numbers and counts, and never who, what or with which key. Libraries are left out,
/// because nobody has checked what they would write.
struct Logbook;

struct Book {
    path: PathBuf,
    limits: LogLimits,
    /// `None` if it could not be opened. It is tried again with the next one.
    file: Option<File>,
    size: u64,
    /// When its first entry was written, in seconds.
    begun: u64,
}

impl Book {
    fn open(path: &Path, now: u64) -> Option<Self> {
        let mut book = Self {
            path: path.to_owned(),
            limits: LogLimits::default(),
            file: None,
            size: 0,
            begun: now,
        };
        book.begin(now);
        book.tidy(now);
        book.file.is_some().then_some(book)
    }

    /// Takes away what is not within the limits any more: the file before this one, and this one as well if it alone
    /// is more than may be kept.
    fn tidy(&mut self, now: u64) {
        let before = self.before();
        let size = std::fs::metadata(&before).map_or(0, |known| known.len());
        let is_old = |begun: u64| now.saturating_sub(begun) > 2 * self.limits.oldest_s();
        if size > self.limits.largest() || first_entry(&before).is_some_and(is_old) {
            let _ = std::fs::remove_file(before);
        }
        if self.size > 2 * self.limits.largest() || is_old(self.begun) {
            self.file = None;
            let _ = std::fs::remove_file(&self.path);
            self.begin(now);
        }
    }

    /// Goes on with the file that is there.
    fn begin(&mut self, now: u64) {
        self.begun = first_entry(&self.path).unwrap_or(now);
        let opened = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path);
        self.file = opened.ok();
        let known = self.file.as_ref().and_then(|file| file.metadata().ok());
        self.size = known.map_or(0, |known| known.len());
    }

    fn before(&self) -> PathBuf {
        self.path.with_extension("old.txt")
    }

    fn write(&mut self, line: &str, now: u64) {
        let is_full = self.size > 0 && self.size + line.len() as u64 > self.limits.largest();
        if is_full || now.saturating_sub(self.begun) > self.limits.oldest_s() {
            // Windows only moves what nobody holds.
            self.file = None;
            let moved = std::fs::rename(&self.path, self.before());
            if moved.is_err() {
                // Better to lose the old than to grow for ever.
                let _ = std::fs::remove_file(&self.path);
            }
        }
        if self.file.is_none() {
            self.begin(now);
        }
        if let Some(file) = &mut self.file
            && file.write_all(line.as_bytes()).is_ok()
        {
            self.size += line.len() as u64;
        }
    }
}

/// When it was written, in seconds. Every entry begins with that.
fn first_entry(path: &Path) -> Option<u64> {
    let mut line = String::new();
    let file = File::open(path).ok()?;
    BufReader::new(file).read_line(&mut line).ok()?;
    line.split('.').next()?.parse().ok()
}

/// Starts the log for the whole process. Without one the application works all the same.
pub fn keep_log(file: &Path) {
    let Some(book) = Book::open(file, seconds()) else {
        return;
    };
    if KEPT.set(Mutex::new(book)).is_ok() && log::set_logger(&Logbook).is_ok() {
        log::set_max_level(LevelFilter::Info);
        log::info!("started");
    }
}

/// From now on, also for what is there already.
pub fn limit_log(limits: LogLimits) {
    if let Some(book) = KEPT.get() {
        let mut book = book.lock().unwrap_or_else(PoisonError::into_inner);
        if book.limits != limits {
            book.limits = limits;
            book.tidy(seconds());
        }
    }
}

fn seconds() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_secs()
}

impl Log for Logbook {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target().starts_with("im_")
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let line = format!(
            "{}.{:03} {} {}\n",
            now.as_secs(),
            now.subsec_millis(),
            record.target(),
            record.args()
        );
        if let Some(book) = KEPT.get() {
            let mut book = book.lock().unwrap_or_else(PoisonError::into_inner);
            book.write(&line, now.as_secs());
        }
    }

    fn flush(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 3600;
    const NOW: u64 = 1_800_000_000;

    fn write(book: &mut Book, now: u64, text: &str) {
        book.write(&format!("{now}.000 im_engine {text}\n"), now);
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_default()
    }

    #[test]
    fn the_latest_is_always_there_however_much_is_written() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("log.txt");
        let mut book = Book::open(&path, NOW).unwrap();
        let long = "x".repeat(1000);
        for turn in 0..5000 {
            write(&mut book, NOW, &format!("{turn} {long}"));
        }
        let names = std::fs::read_dir(folder.path()).unwrap();
        let sizes: Vec<_> = names
            .map(|name| name.unwrap().metadata().unwrap().len())
            .collect();
        assert_eq!(sizes.len(), 2);
        assert!(sizes.iter().sum::<u64>() <= 2 * 1024 * 1024, "{sizes:?}");
        let (old, new) = (read(&folder.path().join("log.old.txt")), read(&path));
        assert!(new.contains(" 4999 ") && !old.contains(" 4999 "));
        // Nothing is missing between the two.
        let first_new = new.lines().next().unwrap().split(' ').nth(2).unwrap();
        let before = first_new.parse::<u32>().unwrap() - 1;
        assert!(old.lines().last().unwrap().contains(&format!(" {before} ")));
    }

    #[test]
    fn a_new_start_goes_on_with_it_and_old_entries_go() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("log.txt");
        let old = folder.path().join("log.old.txt");
        write(&mut Book::open(&path, NOW).unwrap(), NOW, "first");
        let mut book = Book::open(&path, NOW + DAY).unwrap();
        write(&mut book, NOW + DAY, "second");
        assert_eq!(read(&path).lines().count(), 2);
        // Also without a new start, for whoever never ends it.
        write(&mut book, NOW + 8 * DAY, "third");
        assert!(read(&old).contains("second") && !read(&path).contains("second"));
        drop(book);
        Book::open(&path, NOW + 10 * DAY).unwrap();
        assert!(old.exists());
        Book::open(&path, NOW + 15 * DAY).unwrap();
        assert!(!old.exists(), "two weeks are over");
    }

    #[test]
    fn a_lower_limit_counts_at_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("log.txt");
        let old = folder.path().join("log.old.txt");
        let mut book = Book::open(&path, NOW).unwrap();
        let limit = |days, megabytes, now, book: &mut Book| {
            book.limits = LogLimits { days, megabytes };
            book.tidy(now);
        };
        limit(30, 10, NOW, &mut book);
        let long = "x".repeat(1000);
        for _ in 0..8000 {
            write(&mut book, NOW, &long);
        }
        let size = |path: &Path| std::fs::metadata(path).map_or(0, |known| known.len());
        assert!(size(&old) > 4 << 20 && size(&path) > 2 << 20);
        limit(30, 1, NOW, &mut book);
        write(&mut book, NOW, "after that");
        assert!(size(&old) + size(&path) <= 1 << 20);
        assert!(read(&path).ends_with("after that\n"));
        limit(1, 1, NOW + 2 * DAY, &mut book);
        write(&mut book, NOW + 2 * DAY, "later");
        assert_eq!(read(&path).lines().count(), 1);
        // Whatever is written into the file with the settings.
        limit(0, 0, NOW, &mut book);
        limit(u32::MAX, u32::MAX, NOW, &mut book);
    }

    #[test]
    fn a_damaged_one_is_no_trouble() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("log.txt");
        std::fs::write(&path, [0xFF, 0xFE, b'\n', 1, 2]).unwrap();
        write(&mut Book::open(&path, NOW).unwrap(), NOW, "goes on");
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.ends_with(b"goes on\n"));
        assert!(Book::open(&folder.path().join("no").join("log.txt"), NOW).is_none());
    }
}
