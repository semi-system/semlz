//! Keeps a call in a file, on a thread of its own: both voices, and what is seen if anything is. It looks like the window
//! of the call: the other side fills the picture, or everybody in a group side by side, and we are small in a corner.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use im_codec::{
    CodedPicture, FilmPicture, OpenH264, Pace, PictureCoder, SPEECH_FRAME, SpeechFrame, Tape,
    i420_size,
};

use crate::sight::{Seen, Window};

const FRAME_MS: u64 = 20;
/// A picture for so many frames of sound, which makes 16 a second.
const FRAMES_PER_PICTURE: u64 = 3;
const PICTURES_PER_SECOND: u32 = 16;
const BITS_PER_SECOND: u32 = 700_000;
/// A whole one so often, so that one can jump to any place.
const WHOLE_EVERY: u64 = 32;
/// The larger side of the picture if nobody is seen yet, and at most.
const USUAL: (u32, u32) = (640, 480);
const LARGEST: u32 = 960;
/// For a group, however many there are.
const FOR_GROUP: (u32, u32) = (960, 720);
/// Between two people of a group.
const GAP: u32 = 4;
/// The tile that a [`Dress`] was drawn for.
const DRESSED_FOR: (u32, u32) = (480, 360);
/// A disk that is slower than that by a second loses some sound.
const WAITING: usize = 50;
/// Less than what may wait.
const LOADS_FOR: Duration = Duration::from_millis(700);

/// How it goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taping {
    /// In seconds, or `None` if nothing is being kept.
    pub seconds: Option<u64>,
    /// Where the last one is.
    pub file: Option<PathBuf>,
    /// The last one could not be written to its end.
    pub failed: bool,
}

/// How somebody in a group looks who shows no picture, and their name. Drawn by the interface, which has the letters.
pub(crate) struct Dress {
    pub(crate) card: FilmPicture,
    pub(crate) label: FilmPicture,
}

/// One of the others, as they are now.
#[derive(Default)]
pub(crate) struct Tile {
    pub(crate) seen: Option<Arc<Seen>>,
    pub(crate) dress: Option<Arc<Dress>>,
}

/// Where the others are looked at.
pub(crate) enum Theirs {
    One(Window),
    Group(Box<dyn Fn() -> Vec<Tile> + Send>),
}

impl Theirs {
    /// One alone is nobody without a picture. In a group everybody has a place.
    fn look(&self) -> Vec<Tile> {
        match self {
            Self::One(window) => {
                let tile = window.look().map(|seen| Tile {
                    seen: Some(seen),
                    dress: None,
                });
                tile.into_iter().collect()
            }
            Self::Group(look) => look(),
        }
    }

    fn is_seen(&self) -> bool {
        self.look().iter().any(|tile| tile.seen.is_some())
    }
}

pub(crate) struct Recorder {
    frames: Option<SyncSender<(SpeechFrame, SpeechFrame)>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Recorder {
    /// `base` is the file without its ending, which says whether there are pictures. `coder` is needed for those,
    /// and may still be on its way.
    pub(crate) fn start(
        base: PathBuf,
        coder: Arc<OnceLock<OpenH264>>,
        theirs: Theirs,
        own: Arc<Mutex<Option<Window>>>,
        told: Arc<Mutex<Taping>>,
    ) -> Option<Self> {
        let (frames, taken) = sync_channel(WAITING);
        let work = move || {
            let mut film = Film {
                base,
                parts: 0,
                coder,
                theirs,
                own,
                own_seen: None,
                told,
            };
            film.run(&taken);
        };
        let thread = thread::Builder::new()
            .name("tape".into())
            .spawn(work)
            .ok()?;
        Some(Self {
            frames: Some(frames),
            thread: Some(thread),
        })
    }

    pub(crate) fn add(&self, theirs: SpeechFrame, ours: SpeechFrame) {
        if let Some(frames) = &self.frames {
            let _ = frames.try_send((theirs, ours));
        }
    }
}

impl Drop for Recorder {
    /// Waits until the file is whole, which takes no longer than writing its end.
    fn drop(&mut self) {
        self.frames = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A window, and the last that was seen in it.
struct Watched {
    window: Window,
    seen: Option<Arc<Seen>>,
}

impl Watched {
    fn new(window: Window) -> Self {
        Self { window, seen: None }
    }

    fn look(&mut self) -> Option<&FilmPicture> {
        self.seen = self.window.look();
        self.seen.as_deref().map(|seen| &seen.picture)
    }
}

struct Film {
    base: PathBuf,
    /// How many files there are of this call.
    parts: u32,
    coder: Arc<OnceLock<OpenH264>>,
    theirs: Theirs,
    own: Arc<Mutex<Option<Window>>>,
    own_seen: Option<Watched>,
    told: Arc<Mutex<Taping>>,
}

struct Pictures {
    coder: PictureCoder,
    size: (u32, u32),
    made: u64,
}

impl Film {
    fn run(&mut self, frames: &Receiver<(SpeechFrame, SpeechFrame)>) {
        let mut total = 0_u64;
        let mut now: Option<(Tape, Option<Pictures>, u64)> = None;
        for (theirs, ours) in frames {
            // Somebody shows themselves only now. A file cannot get pictures later, so another one begins.
            let gets_pictures = matches!(now, Some((_, None, _))) && self.sees_anything();
            if gets_pictures && let Some((tape, _, _)) = now.take() {
                self.keep(tape);
            }
            if now.is_none() {
                now = self.begin();
            }
            let Some((tape, pictures, count)) = &mut now else {
                break;
            };
            let mut good = tape.say(&theirs, &ours);
            *count += 1;
            total += 1;
            if let Some(pictures) = pictures
                && count.is_multiple_of(FRAMES_PER_PICTURE)
            {
                let ms = *count * FRAME_MS;
                if let Some(made) = self.picture(pictures, ms) {
                    good &= tape.show(&made, ms);
                }
            }
            if !good {
                now = None;
                break;
            }
            if total.is_multiple_of(1000 / FRAME_MS) {
                self.tell(|told| told.seconds = Some(total * FRAME_MS / 1000));
            }
        }
        match now {
            Some((tape, _, _)) => self.keep(tape),
            None if total > 0 => self.tell(|told| told.failed = true),
            None => {}
        }
        self.tell(|told| told.seconds = None);
    }

    fn sees_anything(&mut self) -> bool {
        self.coder.get().is_some() && self.is_anything_there()
    }

    fn is_anything_there(&mut self) -> bool {
        self.theirs.is_seen() || self.look_at_ourselves()
    }

    fn look_at_ourselves(&mut self) -> bool {
        let own = self.own.lock().unwrap_or_else(PoisonError::into_inner);
        self.own_seen = own.clone().map(Watched::new);
        self.own_seen
            .as_mut()
            .is_some_and(|own| own.look().is_some())
    }

    fn begin(&mut self) -> Option<(Tape, Option<Pictures>, u64)> {
        self.parts += 1;
        // A fresh system has no folder for downloads. If it cannot be made, opening the file tells.
        if let Some(folder) = self.base.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let (base, part) = (self.base.to_string_lossy().into_owned(), self.parts);
        let name = |ending: &str| free(&base, part, ending);
        // It is loaded in a moment, and a file with nothing but the sound of that moment is of no use.
        let since = Instant::now();
        while self.coder.get().is_none() && since.elapsed() < LOADS_FOR && self.is_anything_there()
        {
            thread::sleep(Duration::from_millis(10));
        }
        if self.sees_anything() {
            let size = match &self.theirs {
                Theirs::One(window) => window
                    .size()
                    .map_or(USUAL, |(width, height)| fitting(width, height)),
                Theirs::Group(_) => FOR_GROUP,
            };
            let pace = Pace {
                pictures_per_second: PICTURES_PER_SECOND,
                bits_per_second: BITS_PER_SECOND,
            };
            let coder = self.coder.get()?.coder(size.0, size.1, pace).ok()?;
            let mut pictures = Pictures {
                coder,
                size,
                made: 0,
            };
            let first = self.picture(&mut pictures, 0)?;
            let path = name("mp4");
            match Tape::start(&path, Some((&first, size.0, size.1))) {
                Ok(tape) => {
                    log::info!("call: it is being kept, with pictures");
                    return Some((tape, Some(pictures), 0));
                }
                Err(_) => {
                    self.tell(|told| told.failed = true);
                    return None;
                }
            }
        }
        let tape = Tape::start(&name("m4a"), None);
        if tape.is_err() {
            self.tell(|told| told.failed = true);
        }
        log::info!("call: it is being kept, only the sound: {}", tape.is_ok());
        Some((tape.ok()?, None, 0))
    }

    fn picture(&mut self, pictures: &mut Pictures, ms: u64) -> Option<CodedPicture> {
        self.look_at_ourselves();
        let own = self.own_seen.as_mut().and_then(Watched::look).cloned();
        let canvas = compose(pictures.size, &self.theirs.look(), own.as_ref());
        let whole = pictures.made.is_multiple_of(WHOLE_EVERY);
        pictures.made += 1;
        let ms = i64::try_from(ms).ok()?;
        pictures.coder.make(&canvas, ms, whole).ok().flatten()
    }

    fn keep(&self, tape: Tape) {
        let seconds = tape.duration_ms() / 1000;
        let finished = tape.finish();
        log::info!("call: {seconds} s were kept: {}", finished.is_ok());
        match finished {
            Ok(path) => self.tell(|told| told.file = Some(path)),
            Err(_) => self.tell(|told| told.failed = true),
        }
    }

    fn tell(&self, change: impl FnOnce(&mut Taping)) {
        change(&mut self.told.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

/// A name that is not taken yet.
fn free(base: &str, from: u32, ending: &str) -> PathBuf {
    let names = (from..).map(|n| match n {
        1 => format!("{base}.{ending}"),
        n => format!("{base} ({n}).{ending}"),
    });
    let mut free = names.map(PathBuf::from).filter(|path| !path.exists());
    free.next().unwrap_or_else(|| Path::new(base).to_owned())
}

/// As large as what is seen, within reason, and even as the coder needs it.
fn fitting(width: u32, height: u32) -> (u32, u32) {
    let most = width.max(height).max(1);
    let side = |side: u32| (side * most.min(LARGEST) / most).max(16) & !1;
    (side(width), side(height))
}

/// All in one picture on black, as brightness and two colours at half the size.
fn compose((width, height): (u32, u32), theirs: &[Tile], own: Option<&FilmPicture>) -> Vec<u8> {
    let area = width as usize * height as usize;
    let mut canvas = vec![128; i420_size(width, height)];
    canvas[..area].fill(16);
    let count = u32::try_from(theirs.len()).unwrap_or(1);
    let columns = count.clamp(1, 2);
    let rows = count.div_ceil(columns).max(1);
    let (room, tall) = (
        ((width - (columns - 1) * GAP) / columns) & !1,
        ((height - (rows - 1) * GAP) / rows) & !1,
    );
    for (n, tile) in (0..).zip(theirs) {
        let (left, top) = (n % columns * (room + GAP), n / columns * (tall + GAP));
        let dress = tile.dress.as_ref();
        let picture = tile.seen.as_ref().map(|seen| &seen.picture);
        if let Some(picture) = picture.or(dress.map(|dress| &dress.card)) {
            let place = (left, top, room, tall);
            paint(&mut canvas, (width, height), picture, place);
        }
        if let Some(label) = dress.map(|dress| &dress.label) {
            let (usual, as_tall) = DRESSED_FOR;
            let part = tall.min(room * as_tall / usual);
            let scaled = |length: u32| length * part / as_tall;
            let (wide, high) = (
                scaled(label.width).min(room),
                scaled(label.height).min(tall),
            );
            let place = (left, top + tall - high, wide, high);
            paint(&mut canvas, (width, height), label, place);
        }
    }
    if let Some(own) = own {
        // A quarter of the width, or everything if we are alone.
        let place = if theirs.is_empty() {
            (0, 0, width, height)
        } else {
            let (small, tall) = (width / 4, height / 4);
            let gap = width / 40;
            (width - small - gap, gap, small, tall)
        };
        paint(&mut canvas, (width, height), own, place);
    }
    canvas
}

/// In the middle of a place, as large as fits.
fn paint(
    canvas: &mut [u8],
    (width, height): (u32, u32),
    picture: &FilmPicture,
    (left, top, room, tall): (u32, u32, u32, u32),
) {
    let (from_width, from_height) = (picture.width.max(1), picture.height.max(1));
    let by_width =
        u64::from(room) * u64::from(from_height) <= u64::from(tall) * u64::from(from_width);
    let (w, h) = if by_width {
        (
            room,
            (u64::from(room) * u64::from(from_height) / u64::from(from_width)) as u32,
        )
    } else {
        (
            (u64::from(tall) * u64::from(from_width) / u64::from(from_height)) as u32,
            tall,
        )
    };
    let (w, h) = (w & !1, h & !1);
    let (left, top) = ((left + (room - w) / 2) & !1, (top + (tall - h) / 2) & !1);
    let area = width as usize * height as usize;
    let (blue, red) = (area, area + area / 4);
    for y in 0..h {
        let from_row = (y * from_height / h * from_width) as usize;
        let row = ((top + y) * width + left) as usize;
        for x in 0..w {
            let at = (from_row + (x * from_width / w) as usize) * 4;
            let [r, g, b] = [0, 1, 2].map(|n| i32::from(picture.pixels[at + n]));
            // As BT.601 has it, in whole numbers.
            canvas[row + x as usize] = ((66 * r + 129 * g + 25 * b + 4224) >> 8) as u8;
            if x % 2 == 0 && y % 2 == 0 {
                let half = ((top + y) / 2 * (width / 2) + (left + x) / 2) as usize;
                canvas[blue + half] = ((-38 * r - 74 * g + 112 * b + 32896) >> 8) as u8;
                canvas[red + half] = ((112 * r - 94 * g - 18 * b + 32896) >> 8) as u8;
            }
        }
    }
}

/// What was said here waits for what is heard at the same time.
#[derive(Default)]
pub(crate) struct Ours(std::collections::VecDeque<SpeechFrame>);

impl Ours {
    pub(crate) fn put(&mut self, frame: SpeechFrame) {
        // A microphone that is faster than the clock must not be late for ever.
        if self.0.len() >= 5 {
            self.0.pop_front();
        }
        self.0.push_back(frame);
    }

    pub(crate) fn next(&mut self) -> SpeechFrame {
        self.0.pop_front().unwrap_or([0.0; SPEECH_FRAME])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: u32, height: u32, color: [u8; 3]) -> FilmPicture {
        let [r, g, b] = color;
        FilmPicture {
            ms: 0,
            width,
            height,
            pixels: [r, g, b, 255].repeat(width as usize * height as usize),
        }
    }

    fn tile(seen: Option<FilmPicture>, dress: Option<Dress>) -> Tile {
        Tile {
            seen: seen.map(|picture| Arc::new(Seen { picture })),
            dress: dress.map(Arc::new),
        }
    }

    #[test]
    fn everybody_in_a_group_has_a_place_with_their_name() {
        let dress = || Dress {
            card: plain(480, 360, [0, 0, 255]),
            label: plain(120, 36, [255, 255, 0]),
        };
        let white = plain(4, 3, [255, 255, 255]);
        let theirs = [
            tile(Some(white), Some(dress())),
            tile(None, Some(dress())),
            tile(None, None),
        ];
        let own = plain(4, 3, [0, 255, 0]);
        let canvas = compose(FOR_GROUP, &theirs, Some(&own));
        let bright = |x: usize, y: usize| canvas[y * 960 + x];
        assert_eq!(
            (bright(240, 100), bright(600, 250)),
            (235, 41),
            "white and blue"
        );
        // Both have a name, whether they are seen or not.
        assert_eq!((bright(10, 350), bright(500, 350)), (210, 210), "yellow");
        assert_eq!(bright(240, 600), 16, "nobody knows them yet");
        assert_eq!(bright(850, 60), 144, "we are in the corner");
        // Whatever the number and the size, nothing is painted beside the picture.
        for count in 0..9 {
            let theirs: Vec<Tile> = (0..count).map(|_| tile(None, Some(dress()))).collect();
            for size in [(16, 16), (18, 960), (960, 720)] {
                assert_eq!(
                    compose(size, &theirs, Some(&own)).len(),
                    i420_size(size.0, size.1)
                );
            }
        }
    }

    #[test]
    fn the_other_side_is_large_and_we_are_in_the_corner() {
        let (width, height) = (400, 300);
        let bright = |canvas: &[u8], x: usize, y: usize| canvas[y * width as usize + x];
        // A tall picture stands in the middle.
        let theirs = [tile(Some(plain(90, 180, [255, 255, 255])), None)];
        let own = plain(64, 48, [0, 255, 0]);
        let canvas = compose((width, height), &theirs, Some(&own));
        assert_eq!(canvas.len(), i420_size(width, height));
        assert_eq!(
            (bright(&canvas, 200, 150), bright(&canvas, 20, 150)),
            (235, 16)
        );
        assert_eq!(bright(&canvas, 340, 40), 144, "green");
        let blue = (width * height) as usize + 20 * 200 + 170;
        assert!(canvas[blue] < 70, "{}", canvas[blue]);
        let alone = compose((width, height), &[], Some(&own));
        assert_eq!(bright(&alone, 200, 150), 144);
        assert!(
            compose((width, height), &[], None)[..120_000]
                .iter()
                .all(|b| *b == 16)
        );
    }

    #[test]
    fn sizes_are_even_and_within_reason() {
        assert_eq!(fitting(480, 640), (480, 640));
        assert_eq!(fitting(1920, 1080), (960, 540));
        assert_eq!(fitting(321, 241), (320, 240));
        assert_eq!(fitting(1, 5000), (16, 960));
    }
}
