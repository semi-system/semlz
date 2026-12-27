use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use rusqlite::Connection;
use tokio::sync::oneshot;

use crate::{DbKey, StoreError, schema};

const READERS: usize = 2;

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// One thread that writes and a few that read, each with a connection of its own.
pub(crate) struct Workers {
    pub(crate) path: PathBuf,
    pub(crate) key: DbKey,
    queues: Mutex<Option<Queues>>,
    readers: Mutex<Vec<JoinHandle<()>>>,
    writer: Mutex<Option<JoinHandle<()>>>,
}

struct Queues {
    write: Sender<Job>,
    read: Sender<Job>,
}

impl Workers {
    pub(crate) fn start(path: &Path, key: &DbKey) -> Result<Self, StoreError> {
        // The writer first: it creates the file and its tables.
        let writer = schema::open_writer(path, key)?;
        let readers: Vec<_> = (0..READERS)
            .map(|_| schema::open_reader(path, key))
            .collect::<Result<_, _>>()?;

        let (write, write_jobs) = channel();
        let (read, read_jobs) = channel();
        let read_jobs = Arc::new(Mutex::new(read_jobs));
        let readers = readers
            .into_iter()
            .map(|db| spawn(db, read_jobs.clone()))
            .collect();
        let writer = spawn(writer, Arc::new(Mutex::new(write_jobs)));
        Ok(Self {
            path: path.to_owned(),
            key: key.clone(),
            queues: Mutex::new(Some(Queues { write, read })),
            readers: Mutex::new(readers),
            writer: Mutex::new(Some(writer)),
        })
    }

    pub(crate) async fn write<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Connection) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StoreError> {
        self.run(|queues| &queues.write, job).await
    }

    pub(crate) async fn read<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Connection) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StoreError> {
        self.run(|queues| &queues.read, job).await
    }

    async fn run<T: Send + 'static>(
        &self,
        queue: impl FnOnce(&Queues) -> &Sender<Job>,
        job: impl FnOnce(&mut Connection) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StoreError> {
        let (reply, answer) = oneshot::channel();
        {
            let queues = lock(&self.queues);
            let job: Job = Box::new(move |db| drop(reply.send(job(db))));
            let queue = queue(queues.as_ref().ok_or(StoreError::Closed)?);
            queue.send(job).map_err(|_| StoreError::Closed)?;
        }
        // No answer means that the job panicked or the store was closed.
        answer.await.unwrap_or(Err(StoreError::Closed))
    }

    /// Lets queued jobs finish, then closes the connections.
    pub(crate) async fn finish(&self) {
        let queues = lock(&self.queues).take();
        let readers = std::mem::take(&mut *lock(&self.readers));
        let writer = lock(&self.writer).take();
        let closed = tokio::task::spawn_blocking(move || {
            let Some(Queues { write, read }) = queues else {
                return;
            };
            drop(read);
            readers.into_iter().for_each(|thread| drop(thread.join()));
            // Last, because only a connection that may write can fold the log into the file.
            drop(write);
            writer.into_iter().for_each(|thread| drop(thread.join()));
        });
        let _ = closed.await;
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn spawn(mut db: Connection, jobs: Arc<Mutex<Receiver<Job>>>) -> JoinHandle<()> {
    thread::spawn(move || {
        loop {
            // The lock is released before the job runs, so another thread can take the next one.
            let job = lock(&jobs).recv();
            let Ok(job) = job else { break };
            // One broken job must not take the database away from all later ones.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut db)));
        }
    })
}
