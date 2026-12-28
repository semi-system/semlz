//! What we show in a call, ourselves or a screen: from the camera to H.264, on a thread of its own.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use im_codec::{
    Camera, CodedPicture, DeviceKind, NoCamera, OpenH264, Output, Pace, PictureCoder, View,
    chosen_device, is_chosen,
};
use tokio::sync::mpsc::{Receiver, Sender, channel, error::TrySendError};

use crate::sight::Window;

/// What a camera gives at most, and what we send.
const PICTURES_PER_SECOND: u32 = 24;
const BITS: std::ops::RangeInclusive<u32> = 120_000..=900_000;
const FIRST_BITS: u32 = 500_000;
/// Small letters take more, and there are fewer pictures.
const MOST_BITS_OF_SCREEN: u32 = 1_800_000;
/// Between two looks at the camera.
const LOOK_EVERY: Duration = Duration::from_millis(5);
/// A camera that says nothing for so long is gone.
const SILENT_FOR: Duration = Duration::from_secs(5);
/// So many pictures may wait to be sent. After that one is left out, and the next is whole.
const WAITING: usize = 8;

/// Why nothing is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotShown {
    NoCamera,
    /// The system does not let us look at it.
    NoScreen,
    /// OpenH264 cannot be fetched, or there is none for this computer.
    NoCoder,
}

#[derive(Default)]
struct Wishes {
    view: Mutex<View>,
    ends: AtomicBool,
    whole: AtomicBool,
    bits: AtomicU32,
}

/// Open for as long as it is held.
pub(crate) struct Studio {
    wishes: Arc<Wishes>,
    made: Receiver<(CodedPicture, u32)>,
    /// The picture as we see it ourselves.
    window: Window,
}

impl Studio {
    /// Takes a moment, and may make the system ask the person.
    pub(crate) fn open(output: Output, library: &Path, view: View) -> Result<Self, NotShown> {
        let library = OpenH264::load(library).map_err(|_| NotShown::NoCoder)?;
        let choice = chosen_device(DeviceKind::Camera);
        let camera = Camera::open_view(output, view).map_err(|NoCamera| nothing(view))?;
        let wishes = Arc::new(Wishes {
            view: Mutex::new(view),
            ..Wishes::default()
        });
        wishes.bits.store(FIRST_BITS, Ordering::Relaxed);
        let window = Window::default();
        let (sender, made) = channel(WAITING);
        let work = {
            let (wishes, window) = (wishes.clone(), window.clone());
            move || {
                film(
                    output,
                    (camera, view, choice),
                    &library,
                    &wishes,
                    &window,
                    &sender,
                )
            }
        };
        thread::Builder::new()
            .name("studio".into())
            .spawn(work)
            .map_err(|_| NotShown::NoCamera)?;
        Ok(Self {
            wishes,
            made,
            window,
        })
    }

    pub(crate) fn window(&self) -> Window {
        self.window.clone()
    }

    /// Shows something else from now on. If that is not possible it ends, instead of going on with what nobody wants
    /// to be seen any more.
    pub(crate) fn turn_to(&self, view: View) {
        *lock(&self.wishes.view) = view;
    }

    /// The next one with its time, or `None` once the camera is gone.
    pub(crate) async fn next(&mut self) -> Option<(CodedPicture, u32)> {
        self.made.recv().await
    }

    /// The other side cannot read what builds upon others any more.
    pub(crate) fn begin_anew(&self) {
        self.wishes.whole.store(true, Ordering::Relaxed);
    }

    /// Follows how much gets lost on the way, from 0 to 255.
    pub(crate) fn follow(&self, lost: u8) {
        let bits = self.wishes.bits.load(Ordering::Relaxed);
        let bits = match lost {
            0..=5 => bits + bits / 20,
            6..=25 => bits,
            _ => bits - bits / 5,
        };
        let most = match *lock(&self.wishes.view) {
            View::Camera => *BITS.end(),
            View::Screen(_) => MOST_BITS_OF_SCREEN,
        };
        let bits = bits.clamp(*BITS.start(), most);
        self.wishes.bits.store(bits, Ordering::Relaxed);
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        self.wishes.ends.store(true, Ordering::Relaxed);
    }
}

/// Why there is nothing to see.
pub(crate) fn nothing(view: View) -> NotShown {
    match view {
        View::Camera => NotShown::NoCamera,
        View::Screen(_) => NotShown::NoScreen,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The camera comes with what it shows, and with what was chosen when it was opened.
fn film(
    output: Output,
    (mut camera, mut view, mut choice): (Camera, View, String),
    library: &OpenH264,
    wishes: &Wishes,
    window: &Window,
    sender: &Sender<(CodedPicture, u32)>,
) {
    let begun = Instant::now();
    let mut coder: Option<(PictureCoder, (u32, u32), u32)> = None;
    let mut last = Instant::now();
    let mut due = begun;
    while !wishes.ends.load(Ordering::Relaxed) {
        let wanted = *lock(&wishes.view);
        let is_other = wanted != view;
        if is_other || view == View::Camera && !is_chosen(DeviceKind::Camera, &choice) {
            choice = chosen_device(DeviceKind::Camera);
            match Camera::open_view(output, wanted) {
                Ok(other) => {
                    camera = other;
                    view = wanted;
                    last = Instant::now();
                }
                Err(NoCamera) if is_other => break,
                // Another camera that cannot be used, or is the same one: we stay with what we have.
                Err(NoCamera) => {}
            }
        }
        let taken = match camera.take() {
            Ok(Some(taken)) => taken,
            Ok(None) if last.elapsed() < SILENT_FOR => {
                thread::sleep(LOOK_EVERY);
                continue;
            }
            Ok(None) | Err(_) => break,
        };
        last = Instant::now();
        window.show(taken.shown);
        // Some cameras give more than we want to send.
        if last < due {
            continue;
        }
        due = (due + Duration::from_secs(1) / PICTURES_PER_SECOND).max(last);
        let size = (taken.width, taken.height);
        let bits = wishes.bits.load(Ordering::Relaxed);
        if coder.as_ref().is_none_or(|(_, of, _)| *of != size) {
            let pace = Pace {
                pictures_per_second: PICTURES_PER_SECOND,
                bits_per_second: bits,
            };
            let Ok(fresh) = library.coder(size.0, size.1, pace) else {
                break;
            };
            coder = Some((fresh, size, bits));
        }
        let Some((coder, _, limit)) = &mut coder else {
            break;
        };
        if limit.abs_diff(bits) > bits / 10 {
            coder.limit(bits);
            *limit = bits;
        }
        let ms = begun.elapsed().as_millis();
        let whole = wishes.whole.swap(false, Ordering::Relaxed);
        let made = coder.make(&taken.i420, i64::try_from(ms).unwrap_or(0), whole);
        let Ok(made) = made else { break };
        let Some(made) = made else { continue };
        // It starts again from 0 after 13 hours, as everybody expects.
        let time = (ms * 90) as u32;
        match sender.try_send((made, time)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => wishes.whole.store(true, Ordering::Relaxed),
            Err(TrySendError::Closed(_)) => break,
        }
    }
    window.close();
}
