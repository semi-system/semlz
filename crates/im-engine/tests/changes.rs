use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use im_engine::{Change, ChangeSet, Waker};
use im_model::{AccountId, ConversationId, ConversationKind, ErrorCode};

#[derive(Default)]
struct CountingWaker(AtomicUsize);

impl CountingWaker {
    fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

impl Waker for CountingWaker {
    fn wake(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn change_set() -> (Arc<CountingWaker>, ChangeSet) {
    let waker = Arc::new(CountingWaker::default());
    (waker.clone(), ChangeSet::new(waker))
}

#[test]
fn burst_wakes_once_and_keeps_one_entry_per_object() {
    let (waker, set) = change_set();
    let account = AccountId::random();

    for _ in 0..10_000 {
        set.mark(Change::Conversations(account));
    }

    assert_eq!(waker.count(), 1);
    assert_eq!(set.take(), vec![Change::Conversations(account)]);
}

#[test]
fn wakes_again_after_take() {
    let (waker, set) = change_set();

    set.mark(Change::Accounts);
    set.take();
    set.mark(Change::Accounts);

    assert_eq!(waker.count(), 2);
    assert_eq!(set.take(), vec![Change::Accounts]);
    assert_eq!(set.take(), vec![]);
}

#[test]
fn different_accounts_are_not_merged() {
    let (_, set) = change_set();

    set.mark(Change::Conversations(AccountId::random()));
    set.mark(Change::Conversations(AccountId::random()));

    assert_eq!(set.take().len(), 2);
}

#[test]
fn every_command_result_is_delivered_in_order() {
    let (_, set) = change_set();
    let done = |request, result| Change::CommandDone { request, result };
    let results = vec![
        done(1, Ok(())),
        done(2, Err(ErrorCode::Network)),
        done(3, Ok(())),
    ];

    results.iter().cloned().for_each(|change| set.mark(change));

    assert_eq!(set.take(), results);
}

#[test]
fn mark_during_take_is_never_lost() {
    const THREADS: usize = 4;
    const PER_THREAD: usize = 1_000;
    let (waker, set) = change_set();
    let account = AccountId::random();
    let finished = AtomicBool::new(false);
    let mut seen = HashSet::new();

    thread::scope(|scope| {
        let collector = scope.spawn(|| {
            let mut seen = HashSet::new();
            while !finished.load(Ordering::SeqCst) {
                seen.extend(set.take());
            }
            seen
        });
        let writers: Vec<_> = (0..THREADS)
            .map(|t| {
                let set = &set;
                scope.spawn(move || {
                    for n in 0..PER_THREAD {
                        let id = ConversationId {
                            kind: ConversationKind::Direct,
                            remote_id: format!("{t}-{n}"),
                        };
                        set.mark(Change::Messages(account, id));
                    }
                })
            })
            .collect();
        writers.into_iter().for_each(|w| w.join().unwrap());
        finished.store(true, Ordering::SeqCst);
        seen = collector.join().unwrap();
    });
    seen.extend(set.take());

    assert_eq!(seen.len(), THREADS * PER_THREAD);
    assert!(waker.count() >= 1);
}

#[test]
fn waker_may_read_the_changes_directly() {
    // A wake-up must not hold the lock, or a waker that reads at once would deadlock.
    struct ReadingWaker(std::sync::OnceLock<Arc<ChangeSet>>, AtomicUsize);
    impl Waker for ReadingWaker {
        fn wake(&self) {
            let taken = self.0.get().unwrap().take().len();
            self.1.fetch_add(taken, Ordering::SeqCst);
        }
    }
    let waker = Arc::new(ReadingWaker(Default::default(), AtomicUsize::new(0)));
    let set = Arc::new(ChangeSet::new(waker.clone()));
    let _ = waker.0.set(set.clone());

    set.mark(Change::Accounts);

    assert_eq!(waker.1.load(Ordering::SeqCst), 1);
}
