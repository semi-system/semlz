use std::collections::VecDeque;
use std::ffi::{c_int, c_void};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use cpal::Stream;

use crate::player::{Gone, Mixer, default_rate, open_output};
use crate::reel::read_reel;
use crate::tempo::Tempo;
use crate::{NotASound, Output, Reel};

/// Larger pictures are made smaller while they are decoded.
const MOST_SIDE: c_int = 1920;
/// How much is decoded ahead: pictures, and sound in parts of a second.
const PICTURES: usize = 5;
const SOUND_S: f64 = 0.4;
/// Films whose sound is stored far from its pictures need more of the latter, up to here.
const MOST_PICTURES: usize = 30;

#[repr(C)]
struct RawFilm {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RawInfo {
    width: i32,
    height: i32,
    turns: i32,
    has_sound: i32,
    duration_ms: i64,
}

#[repr(C)]
struct RawPiece {
    ms: i64,
    data: *const u8,
    samples: *const f32,
    count: i32,
}

unsafe extern "C" {
    fn im_film_open(
        read: unsafe extern "C" fn(*mut c_void, i64, *mut u8, c_int) -> c_int,
        opaque: *mut c_void,
        size: i64,
        most_side: c_int,
        rate: c_int,
        info: *mut RawInfo,
    ) -> *mut RawFilm;
    fn im_film_read(film: *mut RawFilm, piece: *mut RawPiece) -> c_int;
    fn im_film_seek(film: *mut RawFilm, ms: i64);
    fn im_film_close(film: *mut RawFilm);
}

/// One picture, four bytes per pixel, from top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilmPicture {
    pub ms: i64,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug)]
enum Piece {
    Picture(FilmPicture),
    /// Left and right in turns.
    Sound(Vec<f32>),
    End,
}

struct Reader {
    film: *mut RawFilm,
    info: RawInfo,
    /// Where `film` reads from. It knows this place in memory.
    _reel: Box<Arc<dyn Reel>>,
}

// SAFETY: nothing in it belongs to a thread, and it is only used by one at a time.
unsafe impl Send for Reader {}

impl Reader {
    fn open(reel: Arc<dyn Reel>, rate: u32) -> Option<Self> {
        let mut info = RawInfo::default();
        let rate = c_int::try_from(rate).ok()?;
        let size = i64::try_from(reel.size()).ok()?;
        let reel = Box::new(reel);
        let opaque = (&raw const *reel).cast_mut().cast();
        // SAFETY: the reel is kept for as long as the film and is what `read_reel` expects, and `info` is a place to write
        // to.
        let film = unsafe { im_film_open(read_reel, opaque, size, MOST_SIDE, rate, &raw mut info) };
        (!film.is_null()).then_some(Self {
            film,
            info,
            _reel: reel,
        })
    }

    fn read(&mut self) -> Piece {
        let mut piece = RawPiece {
            ms: 0,
            data: std::ptr::null(),
            samples: std::ptr::null(),
            count: 0,
        };
        let (width, height) = (
            self.info.width.unsigned_abs(),
            self.info.height.unsigned_abs(),
        );
        // SAFETY: what comes back holds a whole picture of this size, or so many pairs of
        // samples, until the next call. It is copied before.
        unsafe {
            match im_film_read(self.film, &raw mut piece) {
                1 => Piece::Picture(FilmPicture {
                    ms: piece.ms,
                    width,
                    height,
                    pixels: std::slice::from_raw_parts(
                        piece.data,
                        width as usize * height as usize * 4,
                    )
                    .to_vec(),
                }),
                2 => Piece::Sound(
                    std::slice::from_raw_parts(
                        piece.samples,
                        usize::try_from(piece.count).unwrap_or(0) * 2,
                    )
                    .to_vec(),
                ),
                _ => Piece::End,
            }
        }
    }

    fn seek(&mut self, ms: u32) {
        // SAFETY: the film is open.
        unsafe { im_film_seek(self.film, i64::from(ms)) }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: the film is open, and nobody uses it after this.
        unsafe { im_film_close(self.film) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilmState {
    pub playing: bool,
    /// It would go on, but what comes next is not there yet.
    pub waiting: bool,
    pub position_ms: u32,
    pub duration_ms: u32,
    /// As it has to be shown, after turning.
    pub width: u32,
    pub height: u32,
    /// Clockwise, in quarters.
    pub turns: u8,
}

/// What a film is like, without watching it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilmFacts {
    pub duration_ms: u32,
    /// Its first picture, turned as it has to be shown.
    pub first: FilmPicture,
}

impl FilmFacts {
    /// Takes about as long as decoding one picture.
    pub fn of(bytes: Vec<u8>) -> Result<Self, NotASound> {
        /// Sound that is stored before the first picture.
        const MOST_PIECES: usize = 2_000;
        let mut reader = Reader::open(Arc::new(bytes), 48_000).ok_or(NotASound)?;
        let turns = reader.info.turns.rem_euclid(4);
        let duration_ms = u32::try_from(reader.info.duration_ms).unwrap_or(0);
        for _ in 0..MOST_PIECES {
            match reader.read() {
                Piece::Picture(first) => {
                    let first = (0..turns).fold(first, |picture, _| turned(&picture));
                    return Ok(Self { duration_ms, first });
                }
                Piece::Sound(_) => {}
                Piece::End => break,
            }
        }
        Err(NotASound)
    }
}

/// By a quarter, clockwise.
fn turned(picture: &FilmPicture) -> FilmPicture {
    let (width, height) = (picture.width as usize, picture.height as usize);
    let mut pixels = Vec::with_capacity(picture.pixels.len());
    for x in 0..width {
        for y in (0..height).rev() {
            let at = (y * width + x) * 4;
            pixels.extend_from_slice(&picture.pixels[at..at + 4]);
        }
    }
    FilmPicture {
        ms: picture.ms,
        width: picture.height,
        height: picture.width,
        pixels,
    }
}

/// A film that is being watched. A thread decodes a little ahead, and the sound, if there is any,
/// tells the time.
pub struct Film {
    reel: Arc<dyn Reel>,
    scene: Arc<Scene>,
    output: Output,
    info: RawInfo,
    device: Mutex<Option<Stream>>,
    decoder: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Scene {
    stage: Mutex<Stage>,
    /// There is room again, or something else to do.
    wanted: Condvar,
}

struct Stage {
    rate: u32,
    /// How fast it goes by. 1 is as it was filmed.
    speed: f64,
    silent: bool,
    tempo: Tempo,
    has_sound: bool,
    pictures: VecDeque<FilmPicture>,
    sound: VecDeque<f32>,
    /// In ms.
    place: f64,
    playing: bool,
    /// Until when time has passed, where no device tells it.
    clock: Option<Instant>,
    /// Everything has been decoded.
    decoded: bool,
    /// The next picture is shown at once, whatever the time.
    fresh: bool,
    seek: Option<u32>,
    closed: bool,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            rate: 0,
            speed: 1.0,
            silent: false,
            tempo: Tempo::default(),
            has_sound: false,
            pictures: VecDeque::new(),
            sound: VecDeque::new(),
            place: 0.0,
            playing: false,
            clock: None,
            decoded: false,
            fresh: false,
            seek: None,
            closed: false,
        }
    }
}

impl Stage {
    fn has_room(&self) -> bool {
        let short_of_sound = self.has_sound
            && (self.sound.len() as f64)
                < SOUND_S * f64::from(self.rate) * 2.0 * self.speed.max(1.0)
            && self.pictures.len() < MOST_PICTURES;
        !self.decoded && (self.pictures.len() < PICTURES || short_of_sound)
    }

    /// Everything has been seen and heard.
    fn is_over(&self) -> bool {
        self.decoded
            && self.pictures.is_empty()
            && self.sound.is_empty()
            && self.tempo.is_empty()
            && self.seek.is_none()
    }

    /// Writes the next pair of samples. Time only passes if there is something for it.
    fn pass(&mut self) -> (f32, f32) {
        if !self.playing || self.seek.is_some() {
            return (0.0, 0.0);
        }
        // What was stretched already is heard first, also after the speed is the usual one again.
        let pair = if self.speed == 1.0 && self.tempo.is_empty() {
            self.sound.pop_front().zip(self.sound.pop_front())
        } else {
            let (rate, speed, is_last) = (self.rate, self.speed, self.decoded);
            self.tempo.next(&mut self.sound, rate, speed, is_last)
        };
        // The decoder is behind, unless there is no more sound.
        let waits = pair.is_none() && !self.decoded && self.pictures.len() < PICTURES;
        if !waits {
            self.place += 1000.0 * self.speed / f64::from(self.rate.max(1));
        }
        if self.is_over() {
            self.playing = false;
        }
        pair.filter(|_| !self.silent).unwrap_or_default()
    }

    fn follow_clock(&mut self) {
        if let Some(since) = self.clock {
            let now = Instant::now();
            // Whoever does not look for a while does not want to miss what comes then.
            let passed = now.duration_since(since).as_secs_f64().min(0.25);
            self.clock = Some(now);
            for _ in 0..(passed * f64::from(self.rate)) as usize {
                self.pass();
            }
        }
    }
}

impl Mixer for Scene {
    fn mix(&self, pairs: &mut [(f32, f32)]) {
        {
            let mut stage = lock(&self.stage);
            for pair in pairs {
                *pair = stage.pass();
            }
        }
        self.wanted.notify_one();
    }
}

impl Film {
    /// Opens it at its first picture, halted. Fails if there is nothing to see.
    pub fn open(bytes: Vec<u8>, output: Output) -> Result<Self, NotASound> {
        Self::watch(Arc::new(bytes), output)
    }

    /// The same for one that may still be on its way. Waits for its beginning, and closes the reel in the end.
    pub fn watch(reel: Arc<dyn Reel>, output: Output) -> Result<Self, NotASound> {
        let rate = default_rate(output).unwrap_or(48_000);
        let reader = Reader::open(reel.clone(), rate).ok_or(NotASound)?;
        let info = reader.info;
        let scene = Arc::new(Scene::default());
        {
            let mut stage = lock(&scene.stage);
            stage.rate = rate;
            stage.has_sound = info.has_sound != 0;
            stage.fresh = true;
        }
        let decoder = {
            let scene = scene.clone();
            std::thread::Builder::new()
                .name("film".into())
                .spawn(move || decode(reader, &scene))
                .map_err(|_| NotASound)?
        };
        Ok(Self {
            reel,
            scene,
            output,
            info,
            device: Mutex::default(),
            decoder: Some(decoder),
        })
    }

    /// From where it stands, or from the beginning if it has ended. Without a loudspeaker it is
    /// only seen.
    pub fn play(&self) {
        if self.stage().is_over() {
            self.seek(0);
        }
        self.stage().playing = true;
        let mut device = lock(&self.device);
        if device.is_none() && self.info.has_sound != 0 {
            let rate = self.stage().rate;
            *device = open_output(self.output, rate, self.scene.clone(), &Gone::default()).ok();
        }
        let mut stage = self.stage();
        stage.clock = device.is_none().then(Instant::now);
    }

    pub fn pause(&self) {
        {
            let mut stage = self.stage();
            stage.follow_clock();
            stage.playing = false;
            stage.clock = None;
        }
        *lock(&self.device) = None;
    }

    pub fn seek(&self, position_ms: u32) {
        let mut stage = self.stage();
        let end = u32::try_from(self.info.duration_ms).unwrap_or(0);
        let position_ms = if end > 0 {
            position_ms.min(end)
        } else {
            position_ms
        };
        stage.seek = Some(position_ms);
        stage.place = f64::from(position_ms);
        self.scene.wanted.notify_one();
    }

    /// How fast it goes by, between a quarter and four times as fast as it was filmed. Voices stay as high as they are.
    pub fn set_speed(&self, speed: f64) {
        let mut stage = self.stage();
        stage.follow_clock();
        if speed.is_finite() {
            stage.speed = speed.clamp(0.25, 4.0);
        }
        self.scene.wanted.notify_one();
    }

    /// Nothing is heard, and everything else goes on.
    pub fn set_silent(&self, silent: bool) {
        self.stage().silent = silent;
    }

    /// To be asked for while it plays: this also gives the device back at the end.
    pub fn state(&self) -> FilmState {
        let (playing, waiting, place) = {
            let mut stage = self.stage();
            stage.follow_clock();
            let empty = stage.pictures.is_empty() && stage.sound.is_empty();
            let waiting = (stage.playing && empty || stage.fresh) && !stage.decoded;
            (stage.playing, waiting, stage.place)
        };
        if !playing {
            *lock(&self.device) = None;
        }
        let duration_ms = u32::try_from(self.info.duration_ms).unwrap_or(0);
        let sideways = self.info.turns % 2 == 1;
        let (width, height) = (
            self.info.width.unsigned_abs(),
            self.info.height.unsigned_abs(),
        );
        FilmState {
            playing,
            waiting,
            position_ms: (place as u32).min(duration_ms.max(1)),
            duration_ms,
            width: if sideways { height } else { width },
            height: if sideways { width } else { height },
            turns: u8::try_from(self.info.turns).unwrap_or(0),
        }
    }

    /// The picture to be seen now, if it is another one than the last time.
    pub fn take_picture(&self) -> Option<FilmPicture> {
        let mut stage = self.stage();
        stage.follow_clock();
        if stage.seek.is_some() {
            return None;
        }
        let mut newest = None;
        while let Some(next) = stage.pictures.front() {
            if !(stage.fresh || next.ms as f64 <= stage.place) {
                break;
            }
            stage.fresh = false;
            newest = stage.pictures.pop_front();
        }
        if newest.is_some() {
            self.scene.wanted.notify_one();
        }
        newest
    }

    fn stage(&self) -> MutexGuard<'_, Stage> {
        lock(&self.scene.stage)
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        *lock(&self.device) = None;
        self.stage().closed = true;
        // The decoder may be waiting for bytes.
        self.reel.close();
        self.scene.wanted.notify_one();
        if let Some(decoder) = self.decoder.take() {
            let _ = decoder.join();
        }
    }
}

/// Runs on a thread of its own until the film is closed.
fn decode(mut reader: Reader, scene: &Scene) {
    loop {
        let seek = {
            let mut stage = lock(&scene.stage);
            while !stage.closed && stage.seek.is_none() && !stage.has_room() {
                stage = scene
                    .wanted
                    .wait(stage)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if stage.closed {
                return;
            }
            stage.seek
        };
        if let Some(ms) = seek {
            reader.seek(ms);
            let mut stage = lock(&scene.stage);
            stage.pictures.clear();
            stage.sound.clear();
            stage.tempo.clear();
            stage.decoded = false;
            stage.fresh = true;
            // There may be another one by now.
            if stage.seek == Some(ms) {
                stage.seek = None;
            }
            continue;
        }
        let piece = reader.read();
        let mut stage = lock(&scene.stage);
        if stage.seek.is_some() {
            continue;
        }
        match piece {
            Piece::Picture(picture) => stage.pictures.push_back(picture),
            Piece::Sound(samples) => stage.sound.extend(samples),
            Piece::End => stage.decoded = true,
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
