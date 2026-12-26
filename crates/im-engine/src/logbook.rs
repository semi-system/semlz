use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use log::{LevelFilter, Log, Metadata, Record};

/// Older entries are dropped at the next start once the file is larger.
const KEPT: u64 = 1024 * 1024;
const MAX: u64 = 5 * 1024 * 1024;

/// Writes what our own modules report to a file. They report addresses without parameters,
/// status numbers and counts, and never who, what or with which key. Libraries are left out,
/// because nobody has checked what they would write.
struct Logbook(Mutex<File>);

/// Starts the log for the whole process. Without one the application works all the same.
pub fn keep_log(file: &Path) {
    let small = std::fs::metadata(file).is_ok_and(|known| known.len() < KEPT);
    let opened = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(!small)
        .open(file);
    let Ok(mut opened) = opened else { return };
    if opened.seek(SeekFrom::End(0)).is_ok()
        && log::set_boxed_logger(Box::new(Logbook(Mutex::new(opened)))).is_ok()
    {
        log::set_max_level(LevelFilter::Info);
        log::info!("started");
    }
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
        let mut file = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if file.stream_position().is_ok_and(|size| size < MAX) {
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {}
}
