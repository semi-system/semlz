//! The pictures of everybody in the call of a group, each by itself.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use im_call::{relay, rtp};

use crate::sight::{Sight, Window};

/// More than the service lets into a call. They come from strangers.
const MOST: usize = 8;
/// Packets get lost, and whoever comes later has not heard what was said before.
const ASK_EVERY: Duration = Duration::from_secs(1);

/// Where the picture of each of them is shown, by their short ids.
#[derive(Clone, Default)]
pub(crate) struct Windows(Arc<Mutex<HashMap<u32, Window>>>);

impl Windows {
    pub(crate) fn of(&self, who: u32) -> Option<Window> {
        self.lock().get(&who).cloned()
    }

    pub(crate) fn clear(&self) {
        self.lock().clear();
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<u32, Window>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Face {
    who: u32,
    sight: Sight,
    /// In which sizes there is a picture, the smallest first.
    offers: Vec<u8>,
}

pub(crate) struct Faces {
    windows: Windows,
    all: Vec<Face>,
    asked: Option<Instant>,
}

impl Faces {
    pub(crate) fn new(windows: Windows) -> Self {
        windows.clear();
        Self {
            windows,
            all: Vec::new(),
            asked: None,
        }
    }

    /// The source of a packet is the short id of its sender. Whether it belonged to a picture.
    pub(crate) fn take(&mut self, packet: &[u8]) -> bool {
        let read = rtp::read(packet).filter(|packet| packet.kind != rtp::OPUS);
        let Some(who) = read.map(|packet| packet.source) else {
            return false;
        };
        let face = self.face_of(who);
        face.is_some_and(|face| face.sight.take(packet))
    }

    pub(crate) fn offers(&mut self, who: u32, ids: Vec<u8>) {
        let Some(face) = self.face_of(who) else {
            return;
        };
        if face.offers != ids {
            face.offers = ids;
            self.asked = None;
        }
    }

    /// The others have gone.
    pub(crate) fn keep(&mut self, there: impl Fn(u32) -> bool) {
        self.all.retain(|face| there(face.who));
        self.windows.lock().retain(|who, _| there(*who));
    }

    pub(crate) fn advance(&mut self) {
        self.all.iter_mut().for_each(|face| face.sight.advance());
    }

    pub(crate) fn reports(&mut self, us: u32) -> Vec<Vec<u8>> {
        let reports = self.all.iter_mut();
        reports.flat_map(|face| face.sight.reports(us)).collect()
    }

    /// Whose picture we want in which size, whenever it is time to say so.
    pub(crate) fn wanted(&mut self) -> Option<Vec<(u32, u8)>> {
        let is_due = self.asked.is_none_or(|asked| asked.elapsed() >= ASK_EVERY);
        let offered = self.all.iter().filter(|face| !face.offers.is_empty());
        let count = offered.clone().count();
        if !is_due || count == 0 {
            return None;
        }
        self.asked = Some(Instant::now());
        // One alone fills the window. Several are small, so the second largest is enough.
        let left_out = usize::from(count > 1);
        let wanted = offered.map(|face| {
            let place = face.offers.len().saturating_sub(1 + left_out);
            (face.who, face.offers[place])
        });
        Some(wanted.collect())
    }

    /// For the log.
    pub(crate) fn pictures(&self) -> u32 {
        self.all.iter().map(|face| face.sight.pictures).sum()
    }

    fn face_of(&mut self, who: u32) -> Option<&mut Face> {
        if let Some(n) = self.all.iter().position(|face| face.who == who) {
            return self.all.get_mut(n);
        }
        if who == 0 || self.all.len() >= MOST {
            return None;
        }
        let window = Window::default();
        self.windows.lock().insert(who, window.clone());
        self.all.push(Face {
            who,
            sight: Sight::new(window),
            offers: Vec::new(),
        });
        self.all.last_mut()
    }
}

/// The only size in which ours goes out.
pub(crate) fn our_quality(size: Option<(u32, u32)>) -> relay::Quality {
    let (width, height) = size.unwrap_or((640, 360));
    let narrow = |length: u32| u16::try_from(length).unwrap_or(u16::MAX);
    relay::Quality {
        id: 0,
        kbit: 600,
        width: narrow(width),
        height: narrow(height),
    }
}
