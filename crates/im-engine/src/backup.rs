//! The history in one file, for keeping or for another computer.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use im_model::ErrorCode;
use im_store::{Backup, StoreError};
use tokio::task::{block_in_place, spawn_blocking};
use zeroize::Zeroizing;

use crate::account::Account;

/// So many are taken in at once. What arrives meanwhile gets its turn in between.
const PART: usize = 500;
/// The copy of a file that is being read, beside the database.
const COPY: &str = "taking-in";

/// Tells a thread to end when whoever waits for it is gone.
struct Stop(Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Account {
    /// Tells how many messages are in the file.
    pub(crate) async fn back_up(
        &self,
        to: &Path,
        password: &str,
        progressed: impl Fn(u64, u64) + Send + 'static,
    ) -> Result<u64, ErrorCode> {
        let session = self.session()?;
        let store = self.store().ok_or(ErrorCode::Internal)?;
        let stop = Stop(Arc::default());
        let stopped = stop.0.clone();
        let goes_on = move |done, all| {
            progressed(done, all);
            !stopped.load(Ordering::Relaxed)
        };
        let written = store.back_up(to, password, &session.remote_uid, goes_on);
        written.await.map_err(problem)
    }

    /// Adds what is in the file and not here. Tells how many messages the file has.
    pub(crate) async fn take_in(
        &self,
        from: PathBuf,
        password: Zeroizing<String>,
        progressed: impl Fn(u64, u64),
    ) -> Result<u64, ErrorCode> {
        let session = self.session()?;
        let store = self.store().ok_or(ErrorCode::Internal)?;
        // One that was stopped may still be about to remove its own.
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let copy = self.folder.join(format!("{COPY}-{number}.db"));
        let opened =
            spawn_blocking(move || Backup::open(&from, &copy, &password, &session.remote_uid));
        let mut backup = opened
            .await
            .map_err(|_| ErrorCode::Internal)?
            .map_err(problem)?;
        let all = backup.len() as u64;
        let mut done = 0;
        while done < all {
            progressed(done, all);
            let messages = block_in_place(|| backup.next(PART)).map_err(problem)?;
            done = (done + PART as u64).min(all);
            self.keep_old(messages).await?;
        }
        let rest =
            block_in_place(|| Ok((backup.people()?, backup.reactions()?, backup.receipts()?)));
        let (people, reactions, receipts) = rest.map_err(problem)?;
        store.name_unknown(people).await.map_err(problem)?;
        for part in reactions.chunks(PART) {
            let part = part.to_vec();
            store.apply_reactions(part, None).await.map_err(problem)?;
        }
        store.apply_receipts(receipts).await.map_err(problem)?;
        self.refresh_shown().await;
        progressed(all, all);
        Ok(all)
    }
}

fn problem(error: StoreError) -> ErrorCode {
    match error {
        StoreError::WrongKey => ErrorCode::Rejected,
        StoreError::OtherAccount => ErrorCode::WrongAccount,
        StoreError::NewerSchema(_) | StoreError::Corrupt => ErrorCode::Unavailable,
        _ => ErrorCode::Internal,
    }
}
