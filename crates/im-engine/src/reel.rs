//! Films that are watched while they are fetched. Only what is near the place that is looked at is asked for, so a film
//! begins at once, however long it is.

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use im_codec::Reel;
use im_model::ErrorCode;
use im_transport::{HttpClient, NetError};
use tokio::sync::Notify;
use tokio::time::sleep;
use url::Url;

const BLOCK: u64 = 64 << 10;
/// How far ahead is fetched, and how little of that is left when it goes on.
const AHEAD: u64 = 24 << 20;
const LOW: u64 = 12 << 20;
/// A place a little further on is reached sooner by waiting than by asking for it.
const NEAR: u64 = 1 << 20;
/// More than this is not held in memory. What is furthest from the place that is looked at goes first.
const MOST: u64 = 96 << 20;
/// How often in a row nothing may come.
const TRIES: u32 = 6;

pub(crate) struct FilmReel {
    size: u64,
    state: Mutex<State>,
    /// For whoever reads.
    arrived: Condvar,
    /// For whoever fetches.
    asked: Notify,
}

#[derive(Default)]
struct State {
    /// By number. All are whole, but the last one of the film can be shorter.
    blocks: BTreeMap<u64, Vec<u8>>,
    /// The place that was read last.
    wanted: u64,
    /// Nothing came for too long. Whoever reads next has it tried again.
    broken: bool,
    closed: bool,
}

enum Next {
    From(u64),
    Wait,
    Over,
}

/// How a film at an address can be watched.
pub(crate) enum Offer {
    InParts(Arc<FilmReel>),
    /// The server only gives it as a whole.
    Whole,
}

impl FilmReel {
    /// Asks for the beginning. `Self::fetch` has to go on from there.
    pub(crate) async fn begin(http: &HttpClient, url: &Url) -> Result<Offer, ErrorCode> {
        let (mut first, mut size) = (Vec::new(), None);
        let status = http.download_from(url.clone(), 0, |piece, part| {
            first.extend_from_slice(piece);
            size = part.size.filter(|_| part.can_begin_anywhere);
            size.is_some() && (first.len() as u64) < BLOCK
        });
        match status.await {
            // We ended it.
            Ok(200 | 206) | Err(NetError::TooLarge) => {}
            other => {
                return Err(crate::media::outcome(other)
                    .err()
                    .unwrap_or(ErrorCode::Network));
            }
        }
        let Some(size) = size.filter(|size| *size > 0) else {
            return Ok(Offer::Whole);
        };
        let reel = Self {
            size,
            state: Mutex::default(),
            arrived: Condvar::new(),
            asked: Notify::new(),
        };
        first.truncate(usize::try_from(BLOCK.min(size)).unwrap_or(usize::MAX));
        if first.len() as u64 == BLOCK.min(size) {
            reel.lock().blocks.insert(0, first);
        }
        Ok(Offer::InParts(Arc::new(reel)))
    }

    /// Fetches what is wanted until nobody reads any more, or everything is there. Then it returns the whole film, if that
    /// is no more than is held at once.
    pub(crate) async fn fetch(self: Arc<Self>, http: HttpClient, url: Url) -> Option<Vec<u8>> {
        let mut failures = 0;
        loop {
            let from = match self.next() {
                Next::From(from) => from,
                Next::Wait => {
                    self.asked.notified().await;
                    continue;
                }
                Next::Over => return self.whole(),
            };
            let (mut place, mut pending) = (from, Vec::new());
            let status = http.download_from(url.clone(), from, |piece, _| {
                failures = 0;
                pending.extend_from_slice(piece);
                while let Some(length) = self.length_at(place).filter(|l| pending.len() >= *l) {
                    let rest = pending.split_off(length);
                    let block = std::mem::replace(&mut pending, rest);
                    place += block.len() as u64;
                    if !self.keep(place, block) {
                        return false;
                    }
                }
                true
            });
            match status.await {
                Ok(206 | 200) | Err(NetError::TooLarge) => continue,
                Ok(status) => log::info!("a part of a film was refused: {status}"),
                Err(error) => log::info!("a part of a film did not come: {error}"),
            }
            failures += 1;
            if failures >= TRIES {
                failures = 0;
                self.lock().broken = true;
                self.arrived.notify_all();
                self.asked.notified().await;
            } else {
                sleep(Duration::from_millis(300) * failures * failures).await;
            }
        }
    }

    /// Of the block that begins at this place, or `None` at the end.
    fn length_at(&self, place: u64) -> Option<usize> {
        let length = self.size.saturating_sub(place).min(BLOCK);
        usize::try_from(length).ok().filter(|length| *length > 0)
    }

    /// Takes a block that ends at `place`. Tells whether the one behind it should come as well.
    fn keep(&self, place: u64, block: Vec<u8>) -> bool {
        let mut state = self.lock();
        let number = (place - 1) / BLOCK;
        state.blocks.insert(number, block);
        while state.blocks.len() as u64 > MOST / BLOCK {
            state.drop_furthest();
        }
        self.arrived.notify_all();
        if state.closed || place >= self.size {
            return false;
        }
        let missing = self.missing(&state, state.wanted);
        let reached = missing.is_some_and(|missing| (place..=place + NEAR).contains(&missing));
        reached && place < state.wanted + AHEAD
    }

    /// Where the first bytes are missing from this place on.
    fn missing(&self, state: &State, place: u64) -> Option<u64> {
        let last = self.size.div_ceil(BLOCK);
        (place / BLOCK..last)
            .find(|number| !state.blocks.contains_key(number))
            .map(|number| number * BLOCK)
    }

    fn next(&self) -> Next {
        let state = self.lock();
        if state.closed {
            return Next::Over;
        }
        let small = self.size <= MOST;
        match self.missing(&state, state.wanted) {
            Some(missing) if missing <= state.wanted + LOW => Next::From(missing),
            Some(_) => Next::Wait,
            // What was passed over, so that all of it can be kept.
            None if small => self.missing(&state, 0).map_or(Next::Over, Next::From),
            None => Next::Wait,
        }
    }

    fn whole(&self) -> Option<Vec<u8>> {
        let state = self.lock();
        let all = self.size <= MOST && self.missing(&state, 0).is_none();
        all.then(|| state.blocks.values().flatten().copied().collect())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn drop_furthest(&mut self) {
        let here = self.wanted / BLOCK;
        let ends = (self.blocks.keys().next(), self.blocks.keys().next_back());
        if let (Some(&first), Some(&last)) = ends {
            let goes = if here.abs_diff(first) >= here.abs_diff(last) {
                first
            } else {
                last
            };
            self.blocks.remove(&goes);
        }
    }
}

impl Reel for FilmReel {
    fn size(&self) -> u64 {
        self.size
    }

    fn read(&self, place: u64, to: &mut [u8]) -> usize {
        let mut state = self.lock();
        state.wanted = place;
        state.broken = false;
        self.asked.notify_one();
        while place < self.size && !state.closed && !state.broken {
            if let Some(block) = state.blocks.get(&(place / BLOCK)) {
                let start = usize::try_from(place % BLOCK).unwrap_or(0);
                let rest = block.get(start..).unwrap_or_default();
                let count = rest.len().min(to.len());
                to[..count].copy_from_slice(&rest[..count]);
                return count;
            }
            state = self
                .arrived
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        0
    }

    fn close(&self) {
        self.lock().closed = true;
        self.arrived.notify_all();
        self.asked.notify_one();
    }
}

/// Closes a reel that nobody has taken over, so that no thread waits for it.
pub(crate) struct Unwatched(pub(crate) Option<Arc<FilmReel>>);

impl Drop for Unwatched {
    fn drop(&mut self) {
        if let Some(reel) = self.0.take() {
            reel.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use im_testserver::TestServer;
    use tokio::task::spawn_blocking;

    use super::*;

    /// No two blocks are alike.
    fn film(size: usize) -> Vec<u8> {
        (0..size).map(|at| (at * 7 + at / 251) as u8).collect()
    }

    fn read(reel: &FilmReel, place: u64, count: usize) -> Vec<u8> {
        let mut all = vec![0; count];
        let mut done = 0;
        while done < count {
            match reel.read(place + done as u64, &mut all[done..]) {
                0 => break,
                more => done += more,
            }
        }
        all.truncate(done);
        all
    }

    async fn begin(server: &TestServer, name: &str, bytes: &[u8]) -> (HttpClient, Url, Offer) {
        let url = Url::parse(&server.put_file(name, bytes.to_vec())).unwrap();
        let http = server.client();
        let offer = FilmReel::begin(&http, &url).await.unwrap();
        (http, url, offer)
    }

    fn on_a_runtime(run: impl Future<Output = ()>) {
        tokio::runtime::Runtime::new().unwrap().block_on(run);
    }

    #[test]
    fn it_is_read_from_any_place_and_is_whole_in_the_end() {
        let server = TestServer::start();
        on_a_runtime(async {
            let bytes = film(5_000_003);
            let (http, url, offer) = begin(&server, "a", &bytes).await;
            let Offer::InParts(reel) = offer else {
                panic!("the server gives parts")
            };
            assert_eq!(reel.size(), 5_000_003);
            let fetched = tokio::spawn(reel.clone().fetch(http, url));
            let expected = bytes.clone();
            // The end first, as FFmpeg does it where the list of pictures is there.
            let read = spawn_blocking(move || {
                for (place, count) in [
                    (4_999_000, 5_000),
                    (0, 100),
                    (65_530, 200_000),
                    (2_500_001, 1),
                ] {
                    let end = expected.len().min(place + count);
                    assert!(
                        read(&reel, place as u64, count) == expected[place..end],
                        "{place}"
                    );
                }
                assert!(read(&reel, 5_000_003, 10).is_empty());
            });
            read.await.unwrap();
            assert!(fetched.await.unwrap().unwrap() == bytes);
        });
    }

    #[test]
    fn whoever_waits_is_let_go() {
        let server = TestServer::start();
        on_a_runtime(async {
            let (_, _, offer) = begin(&server, "a", &film(1_000_000)).await;
            let Offer::InParts(reel) = offer else {
                panic!("the server gives parts")
            };
            // Nobody fetches this one.
            let reader = reel.clone();
            let waiting = spawn_blocking(move || read(&reader, 900_000, 10));
            sleep(Duration::from_millis(50)).await;
            assert!(!waiting.is_finished());
            let start = Instant::now();
            drop(Unwatched(Some(reel)));
            assert!(waiting.await.unwrap().is_empty());
            assert!(start.elapsed() < Duration::from_secs(1));
        });
    }

    #[test]
    fn a_server_may_only_know_whole_files() {
        let server = TestServer::start();
        on_a_runtime(async {
            let (.., offer) = begin(&server, "whole", &film(1_000)).await;
            assert!(matches!(offer, Offer::Whole));
        });
    }

    #[test]
    fn not_more_is_held_than_there_is_room_for() {
        let mut state = State {
            wanted: 500 * BLOCK,
            ..State::default()
        };
        for number in [0, 400, 499, 500, 501, 700] {
            state.blocks.insert(number, vec![]);
        }
        for left in [
            &[400, 499, 500, 501, 700][..],
            &[400, 499, 500, 501],
            &[499, 500, 501],
        ] {
            state.drop_furthest();
            assert_eq!(state.blocks.keys().copied().collect::<Vec<_>>(), left);
        }
    }
}
