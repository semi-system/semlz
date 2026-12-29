//! The history in one file, for keeping or for another computer.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use im_chat::ForPhone;
use im_model::{AccountId, ErrorCode};
use im_store::{Backup, StoreError};
use tokio::task::{block_in_place, spawn_blocking};
use zeroize::Zeroizing;

use crate::account::Account;
use crate::history::NAME;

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

/// Files that go away in the end, whatever happens.
pub(crate) struct Leftovers<const N: usize>(pub(crate) [PathBuf; N]);

impl<const N: usize> Drop for Leftovers<N> {
    fn drop(&mut self) {
        for file in &self.0 {
            let _ = std::fs::remove_file(file);
        }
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

    /// Hands everything that is here to the phone, which restores it once somebody agrees there. Tells how many
    /// messages it gets. Of `progressed`, the second number is always the same.
    pub(crate) async fn back_up_for_phone(
        &self,
        progressed: impl Fn(u64, u64) + Clone + Send + 'static,
    ) -> Result<u64, ErrorCode> {
        const WHOLE: u64 = 1000;
        /// Until the copy is made, and until everything is packed.
        const COPIED: u64 = 200;
        const PACKED: u64 = 700;
        let session = self.session()?;
        let store = self.store().ok_or(ErrorCode::Internal)?;
        let _occupied = self.history.occupy()?;
        // It is only packed after that, because what is packed has to arrive within half an hour.
        let files = Leftovers(["", "-copy", "-packed"].map(|end| {
            let name = format!("for-the-phone{end}");
            self.folder.join(name)
        }));
        let [whole, copy, packed] = &files.0;
        let password = Zeroizing::new(AccountId::random().to_string());
        let stop = Stop(Arc::default());
        let stopped = stop.0.clone();
        let tell = progressed.clone();
        let goes_on = move |done: u64, all: u64| {
            tell(done * COPIED / all.max(1), WHOLE);
            !stopped.load(Ordering::Relaxed)
        };
        let written = store.back_up(whole, &password, &session.remote_uid, goes_on);
        written.await.map_err(problem)?;
        let opened = block_in_place(|| Backup::open(whole, copy, &password, &session.remote_uid));
        let mut backup = opened.map_err(problem)?;
        if backup.is_empty() {
            return Err(ErrorCode::NotFound);
        }
        let outbox = &self.history.outbox;
        let mut made = ForPhone::begin(&self.http, &session, outbox, packed).await?;
        let all = backup.len().max(1) as u64;
        let mut done = 0;
        while done < backup.len() as u64 {
            progressed(COPIED + done * (PACKED - COPIED) / all, WHOLE);
            let messages = block_in_place(|| backup.next(PART)).map_err(problem)?;
            made.add(&messages).await?;
            done += PART as u64;
        }
        let handed = made.hand_over(NAME, |done, all| {
            progressed(PACKED + done * (WHOLE - PACKED) / all.max(1), WHOLE);
        });
        Ok(handed.await?.messages)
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
