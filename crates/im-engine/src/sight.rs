//! The pictures of the other side in a call, from packets to something that can be shown.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use im_call::picture::{Assembler, CLOCK, Codec, Picture};
use im_call::{rtcp, rtp};
use im_codec::FilmPicture;

/// So long nothing comes before we say that there is no picture any more.
const GONE_AFTER: Duration = Duration::from_secs(3);
const ASK_AGAIN_EVERY: Duration = Duration::from_millis(40);
const ASK_WHOLE_EVERY: Duration = Duration::from_millis(600);
const REPORT_EVERY: Duration = Duration::from_secs(1);
/// So many wait to be decoded. A computer that is slower than that begins again with a whole one.
const WAITING: usize = 16;

/// The latest picture, for whoever shows it.
#[derive(Clone, Default)]
pub(crate) struct Window(Arc<Mutex<Shown>>);

#[derive(Default)]
struct Shown {
    latest: Option<Arc<Seen>>,
    /// Whoever shows it has it already.
    is_taken: bool,
}

pub(crate) struct Seen {
    pub(crate) picture: FilmPicture,
}

impl Window {
    /// Its width and height, or `None` if there is nothing to see.
    pub(crate) fn size(&self) -> Option<(u32, u32)> {
        let shown = self.lock();
        let picture = &shown.latest.as_ref()?.picture;
        Some((picture.width, picture.height))
    }

    /// The latest one, unless it has been taken already.
    pub(crate) fn take(&self) -> Option<FilmPicture> {
        let mut shown = self.lock();
        if std::mem::replace(&mut shown.is_taken, true) {
            return None;
        }
        shown.latest.as_ref().map(|seen| seen.picture.clone())
    }

    /// The latest one, whoever has taken it.
    pub(crate) fn look(&self) -> Option<Arc<Seen>> {
        self.lock().latest.clone()
    }

    pub(crate) fn close(&self) {
        *self.lock() = Shown::default();
    }

    pub(crate) fn show(&self, picture: FilmPicture) {
        *self.lock() = Shown {
            latest: Some(Arc::new(Seen { picture })),
            is_taken: false,
        };
    }

    fn lock(&self) -> MutexGuard<'_, Shown> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Puts pictures together, has them decoded on a thread of their own so that no sound waits for them, and
/// says what the other side has to be told.
pub(crate) struct Sight {
    window: Window,
    since: Instant,
    assembler: Assembler,
    received: rtcp::Received,
    /// Only in a room: which size it is that comes, and up to when.
    lane: Option<(u8, u32)>,
    /// Closed with this, which ends the thread.
    decoder: Option<SyncSender<Picture>>,
    /// The decoder could not read one.
    is_lost: Arc<AtomicBool>,
    /// Too many were waiting. The next one that is wanted has to stand by itself.
    skips: bool,
    last: Option<Instant>,
    asked_again: Option<Instant>,
    asked_whole: Option<Instant>,
    reported: Option<Instant>,
    /// For the log.
    pub(crate) pictures: u32,
    pub(crate) wholes_asked: u32,
}

impl Sight {
    pub(crate) fn new(window: Window) -> Self {
        Self {
            window,
            since: Instant::now(),
            assembler: Assembler::default(),
            received: rtcp::Received::with_clock(CLOCK),
            lane: None,
            decoder: None,
            is_lost: Arc::default(),
            skips: false,
            last: None,
            asked_again: None,
            asked_whole: None,
            reported: None,
            pictures: 0,
            wholes_asked: 0,
        }
    }

    /// Whether it belonged to a picture.
    pub(crate) fn take(&mut self, packet: &[u8]) -> bool {
        let Some(mut packet) = rtp::read(packet).filter(|packet| packet.kind != rtp::OPUS) else {
            return false;
        };
        let now = self.now();
        let number = packet.sequence;
        if let Some(mark) = packet.mark {
            if !self.follow(mark, packet.timestamp) {
                return true;
            }
            packet.sequence = mark.sequence;
        }
        if !self.assembler.put(&packet, now) {
            return false;
        }
        self.last = Some(Instant::now());
        self.received
            .note(packet.source, number, packet.timestamp, now);
        true
    }

    /// The relay may change to another size at any time. Its packets have numbers of their own and begin with a whole
    /// picture, and some of the size before may still come late. Whether the packet is of use.
    fn follow(&mut self, mark: rtp::Mark, time: u32) -> bool {
        if mark.layer % 3 > mark.target % 3 {
            return false;
        }
        let lane = mark.layer - mark.layer % 3 + mark.target % 3;
        match self.lane {
            Some((known, latest)) if known == lane => {
                let is_later = time.wrapping_sub(latest).cast_signed() > 0;
                self.lane = Some((lane, if is_later { time } else { latest }));
            }
            Some((_, latest)) if time.wrapping_sub(latest).cast_signed() <= 0 => return false,
            _ => {
                self.lane = Some((lane, time));
                self.assembler = Assembler::default();
            }
        }
        true
    }

    /// Goes on with whatever is complete. To be done every now and then.
    pub(crate) fn advance(&mut self) {
        let Some(last) = self.last else { return };
        if last.elapsed() > GONE_AFTER {
            self.window.close();
            self.last = None;
            return;
        }
        let now = self.now();
        while let Some(picture) = self.assembler.next(now) {
            // We say that we cannot read others.
            if picture.codec != Codec::H264 || self.skips && !picture.is_whole {
                continue;
            }
            self.pictures += 1;
            let sent = self.decoder().map(|decoder| decoder.try_send(picture));
            match sent {
                Some(Ok(())) => self.skips = false,
                Some(Err(TrySendError::Full(_))) => self.skips = true,
                Some(Err(TrySendError::Disconnected(_))) | None => self.decoder = None,
            }
        }
    }

    /// What has to be sent to the other side now, from `us`.
    pub(crate) fn reports(&mut self, us: u32) -> Vec<Vec<u8>> {
        let mut reports = Vec::new();
        let Some(them) = self.received.source().filter(|_| self.is_shown()) else {
            return reports;
        };
        if is_due(&mut self.reported, REPORT_EVERY) {
            let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
            let now = u64::try_from(now.as_millis()).unwrap_or(0);
            let now = rtcp::Moment::from_unix_ms(now);
            reports.push(rtcp::receipt(us, &mut self.received, now));
        }
        let is_lost = self.is_lost.load(Ordering::Relaxed);
        if self.assembler.needs_whole() || self.skips || is_lost {
            if is_due(&mut self.asked_whole, ASK_WHOLE_EVERY) {
                self.wholes_asked += 1;
                reports.push(rtcp::ask_for_whole(us, them));
            }
            return reports;
        }
        let missing = self.assembler.missing();
        if !missing.is_empty() && is_due(&mut self.asked_again, ASK_AGAIN_EVERY) {
            reports.push(rtcp::ask_again(us, them, &missing));
        }
        reports
    }

    /// Whether pictures still come. Nobody is asked for more after the camera was switched off.
    fn is_shown(&self) -> bool {
        self.last.is_some_and(|last| last.elapsed() <= GONE_AFTER)
    }

    fn now(&self) -> u64 {
        u64::try_from(self.since.elapsed().as_millis()).unwrap_or(0)
    }

    fn decoder(&mut self) -> Option<&SyncSender<Picture>> {
        if self.decoder.is_none() {
            let (sender, waiting) = sync_channel::<Picture>(WAITING);
            let (window, is_lost) = (self.window.clone(), self.is_lost.clone());
            let work = move || {
                let Some(mut sight) = im_codec::Sight::open() else {
                    return;
                };
                let mut reads = false;
                for picture in waiting {
                    // After a failure those that build upon others would show nonsense.
                    if !reads && !picture.is_whole {
                        continue;
                    }
                    let seen = sight.look(&picture.bytes);
                    reads = seen.is_ok();
                    is_lost.store(!reads, Ordering::Relaxed);
                    if let Ok(Some(seen)) = seen {
                        window.show(seen);
                    }
                }
            };
            let thread = std::thread::Builder::new().name("sight".into());
            self.decoder = thread.spawn(work).is_ok().then_some(sender);
        }
        self.decoder.as_ref()
    }
}

fn is_due(last: &mut Option<Instant>, every: Duration) -> bool {
    let is_due = last.is_none_or(|last| last.elapsed() >= every);
    if is_due {
        *last = Some(Instant::now());
    }
    is_due
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_size_takes_over_and_what_is_late_does_not_come_back() {
        let mut sight = Sight::new(Window::default());
        let mut comes = |layer: u8, target: u8, time: u32| {
            let mark = rtp::Mark {
                layer,
                target,
                sequence: 1,
            };
            sight.follow(mark, time)
        };
        assert!(comes(0, 0, u32::MAX - 5) && comes(0, 0, 10));
        assert!(!comes(3, 3, 5), "older than what is shown");
        assert!(comes(3, 3, 20));
        assert!(!comes(0, 0, 15));
        // Pictures in between, which may be left out.
        assert!(!comes(5, 4, 30) && comes(4, 4, 31));
    }
}
