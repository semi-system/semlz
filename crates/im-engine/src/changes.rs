use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use im_model::{AccountId, ConversationId, ErrorCode};

pub type RequestId = u64;
pub type LoginId = u64;

/// Tells the interface, from any thread, that there is something to `take`.
pub trait Waker: Send + Sync {
    fn wake(&self);
}

/// What the interface should read again. Carries no data, so repeats can be dropped.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Change {
    Login(LoginId),
    Accounts,
    Conversations(AccountId),
    Contacts(AccountId),
    Messages(AccountId, ConversationId),
    /// Someone is writing there, by their id. What they write is told to nobody.
    Typing(AccountId, ConversationId, String),
    /// Somewhere there is a reminder or a pinned message more or less, or a poll or a note has changed.
    Reminders(AccountId),
    /// Texts that are to be sent later have come or gone.
    Later(AccountId),
    /// A transfer has moved on.
    Progress(RequestId),
    /// Files on their way out have moved on.
    Sending(AccountId),
    /// The call has moved on, or there is a new one.
    Call,
    CommandDone {
        request: RequestId,
        result: Result<(), ErrorCode>,
    },
}

/// Collects changes between two reads by the interface. However many arrive, each object is
/// kept once and the interface is woken once.
pub struct ChangeSet {
    waker: Arc<dyn Waker>,
    pending: Mutex<Pending>,
}

#[derive(Default)]
struct Pending {
    known: HashSet<Change>,
    objects: Vec<Change>,
    results: Vec<Change>,
    awake: bool,
}

impl ChangeSet {
    pub fn new(waker: Arc<dyn Waker>) -> Self {
        Self {
            waker,
            pending: Mutex::default(),
        }
    }

    pub fn mark(&self, change: Change) {
        let must_wake = {
            let mut pending = self.lock();
            if matches!(change, Change::CommandDone { .. }) {
                pending.results.push(change);
            } else if pending.known.insert(change.clone()) {
                pending.objects.push(change);
            }
            !std::mem::replace(&mut pending.awake, true)
        };
        // Outside the lock: the waker may call `take` right away.
        if must_wake {
            self.waker.wake();
        }
    }

    /// Changed objects first, then command results, so data is announced before "done".
    pub fn take(&self) -> Vec<Change> {
        let Pending {
            mut objects,
            results,
            ..
        } = std::mem::take(&mut *self.lock());
        objects.extend(results);
        objects
    }

    fn lock(&self) -> MutexGuard<'_, Pending> {
        // Every update leaves `Pending` consistent, so a panic elsewhere does not spoil it.
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
