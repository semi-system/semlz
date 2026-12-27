//! Speech during a call: packed into Opus and out of it again, and freed of the echo of the loudspeaker and
//! of the noise in the room. Everything is one channel at 16 kHz.
//!
//! The two libraries for it are made by `tools/build_voice.sh`. Most of the time nobody is calling, so they are
//! only loaded when somebody does.

use std::ffi::{c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::Arc;

use libloading::Library;

pub const SPEECH_RATE: u32 = 16_000;
/// 20 ms, which is what one packet holds.
pub const SPEECH_FRAME: usize = 320;

pub type SpeechFrame = [f32; SPEECH_FRAME];

/// Enough for speech that is as clear as in the official client.
const BITS_PER_SECOND: c_int = 24_000;
/// Nothing that we send may be cut into pieces on its way.
const LARGEST: usize = 1000;
/// Of at most 10. The highest is hardly better for speech.
const EFFORT: c_int = 8;

// From opus_defines.h.
const APPLICATION_VOIP: c_int = 2048;
const SET_BITRATE: c_int = 4002;
const SET_COMPLEXITY: c_int = 4010;
const SET_INBAND_FEC: c_int = 4012;
const SET_PACKET_LOSS: c_int = 4014;
const SET_SIGNAL: c_int = 4024;
const SIGNAL_VOICE: c_int = 3001;

/// Of crates/im-webrtc/include/webrtc.h.
const WEBRTC_INTERFACE: c_int = 1;

/// A library is missing or is another one than it should be, or there was no memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoSpeech;

struct Functions {
    encoder_create: unsafe extern "C" fn(i32, c_int, c_int, *mut c_int) -> *mut c_void,
    encoder_ctl: unsafe extern "C" fn(*mut c_void, c_int, ...) -> c_int,
    encode: unsafe extern "C" fn(*mut c_void, *const f32, c_int, *mut u8, i32) -> i32,
    encoder_destroy: unsafe extern "C" fn(*mut c_void),
    decoder_create: unsafe extern "C" fn(i32, c_int, *mut c_int) -> *mut c_void,
    decode: unsafe extern "C" fn(*mut c_void, *const u8, i32, *mut f32, c_int, c_int) -> c_int,
    decoder_destroy: unsafe extern "C" fn(*mut c_void),
    cleaner_new: unsafe extern "C" fn() -> *mut c_void,
    clean: unsafe extern "C" fn(*mut c_void, *const f32, *mut f32, usize) -> c_int,
    cleaner_free: unsafe extern "C" fn(*mut c_void),
    /// Whatever was found in them is only good for as long as they are here.
    _libraries: [Library; 2],
}

/// Everything that a call needs for its sound. Cheap to clone.
#[derive(Clone)]
pub struct Speech(Arc<Functions>);

impl Speech {
    /// Takes a moment.
    pub fn load() -> Result<Self, NoSpeech> {
        let (opus, webrtc) = (open("opus")?, open("webrtc")?);
        // SAFETY: the types are those of the headers of these versions, which our own build has made.
        let functions = unsafe {
            let interface: unsafe extern "C" fn() -> c_int = find(&webrtc, "webrtc_interface")?;
            if interface() != WEBRTC_INTERFACE {
                log::error!("webrtc is of another version");
                return Err(NoSpeech);
            }
            Functions {
                encoder_create: find(&opus, "opus_encoder_create")?,
                encoder_ctl: find(&opus, "opus_encoder_ctl")?,
                encode: find(&opus, "opus_encode_float")?,
                encoder_destroy: find(&opus, "opus_encoder_destroy")?,
                decoder_create: find(&opus, "opus_decoder_create")?,
                decode: find(&opus, "opus_decode_float")?,
                decoder_destroy: find(&opus, "opus_decoder_destroy")?,
                cleaner_new: find(&webrtc, "webrtc_cleaner_new")?,
                clean: find(&webrtc, "webrtc_cleaner_clean")?,
                cleaner_free: find(&webrtc, "webrtc_cleaner_free")?,
                _libraries: [opus, webrtc],
            }
        };
        Ok(Self(Arc::new(functions)))
    }

    pub fn encoder(&self) -> Result<SpeechEncoder, NoSpeech> {
        let mut error = 0;
        // SAFETY: `error` outlives the call.
        let state = unsafe {
            (self.0.encoder_create)(
                SPEECH_RATE.cast_signed(),
                1,
                APPLICATION_VOIP,
                &raw mut error,
            )
        };
        let state = NonNull::new(state).ok_or(NoSpeech)?;
        let encoder = SpeechEncoder {
            speech: self.clone(),
            state,
        };
        for (what, value) in [
            (SET_BITRATE, BITS_PER_SECOND),
            (SET_COMPLEXITY, EFFORT),
            (SET_SIGNAL, SIGNAL_VOICE),
            // Every packet has a rough copy of the one before it, if some get lost.
            (SET_INBAND_FEC, 1),
        ] {
            encoder.set(what, value);
        }
        Ok(encoder)
    }

    pub fn decoder(&self) -> Result<SpeechDecoder, NoSpeech> {
        let mut error = 0;
        // SAFETY: `error` outlives the call.
        let state =
            unsafe { (self.0.decoder_create)(SPEECH_RATE.cast_signed(), 1, &raw mut error) };
        Ok(SpeechDecoder {
            speech: self.clone(),
            state: NonNull::new(state).ok_or(NoSpeech)?,
        })
    }

    pub fn cleaner(&self) -> Result<SpeechCleaner, NoSpeech> {
        // SAFETY: it takes nothing.
        let state = unsafe { (self.0.cleaner_new)() };
        Ok(SpeechCleaner {
            speech: self.clone(),
            state: NonNull::new(state).ok_or(NoSpeech)?,
        })
    }
}

/// Only from the place where our own is, never from wherever the system would look.
fn open(name: &str) -> Result<Library, NoSpeech> {
    let file = libloading::library_filename(name);
    let program = std::env::current_exe().unwrap_or_default();
    let beside = program.parent().unwrap_or(Path::new(""));
    let mut places = vec![
        beside.join(name).join(&file),
        // In a bundle for macOS.
        beside.join("../Frameworks").join(&file),
    ];
    places.extend(built().map(|folder| folder.join(name).join(&file)));
    let Some(place) = places.into_iter().find(|place| place.is_file()) else {
        log::error!("{name} is missing");
        return Err(NoSpeech);
    };
    // SAFETY: both do nothing when they are loaded.
    unsafe { Library::new(place) }.map_err(|error| {
        log::error!("{name} cannot be loaded: {error}");
        NoSpeech
    })
}

/// Where the build has it, for tests.
#[cfg(debug_assertions)]
fn built() -> Option<PathBuf> {
    Some(env!("IM_VOICE_DIR").into())
}

#[cfg(not(debug_assertions))]
fn built() -> Option<PathBuf> {
    None
}

/// # Safety
/// `T` has to be the type that the function has in its header.
unsafe fn find<T: Copy>(library: &Library, name: &str) -> Result<T, NoSpeech> {
    // SAFETY: as the caller promises.
    let found = unsafe { library.get::<T>(name.as_bytes()) };
    found.map(|function| *function).map_err(|_| {
        log::error!("{name} is missing in its library");
        NoSpeech
    })
}

pub struct SpeechEncoder {
    speech: Speech,
    state: NonNull<c_void>,
}

// SAFETY: it is plain memory that belongs to nobody else, and every use takes `&mut self`.
unsafe impl Send for SpeechEncoder {}

impl SpeechEncoder {
    fn set(&self, what: c_int, value: c_int) {
        // SAFETY: all of these requests take exactly one number.
        let result = unsafe { (self.speech.0.encoder_ctl)(self.state.as_ptr(), what, value) };
        debug_assert_eq!(result, 0, "request {what}");
    }

    /// How many of a hundred packets get lost on their way. The more, the better the copies.
    pub fn expect_loss(&mut self, percent: u8) {
        self.set(SET_PACKET_LOSS, c_int::from(percent.min(100)));
    }

    pub fn encode(&mut self, frame: &SpeechFrame) -> Vec<u8> {
        let mut packet = vec![0; LARGEST];
        // SAFETY: both places are as large as is said here.
        let length = unsafe {
            (self.speech.0.encode)(
                self.state.as_ptr(),
                frame.as_ptr(),
                SPEECH_FRAME as c_int,
                packet.as_mut_ptr(),
                LARGEST as i32,
            )
        };
        packet.truncate(usize::try_from(length).unwrap_or(0));
        packet
    }
}

impl Drop for SpeechEncoder {
    fn drop(&mut self) {
        // SAFETY: it was created by the function that belongs to this one, and is not used again.
        unsafe { (self.speech.0.encoder_destroy)(self.state.as_ptr()) }
    }
}

pub struct SpeechDecoder {
    speech: Speech,
    state: NonNull<c_void>,
}

// SAFETY: as for the encoder.
unsafe impl Send for SpeechDecoder {}

impl SpeechDecoder {
    /// What makes no sense sounds as if it had been lost.
    pub fn decode(&mut self, packet: &[u8]) -> SpeechFrame {
        if packet.is_empty() {
            return self.conceal();
        }
        self.run(Some(packet), false)
            .unwrap_or_else(|| self.conceal())
    }

    /// Something that goes with what was heard before, in place of a packet that is missing.
    pub fn conceal(&mut self) -> SpeechFrame {
        self.run(None, false).unwrap_or([0.0; SPEECH_FRAME])
    }

    /// The missing packet as the one after it remembers it. That one is decoded as well afterwards.
    pub fn recover(&mut self, following: &[u8]) -> SpeechFrame {
        self.run(Some(following), true)
            .unwrap_or_else(|| self.conceal())
    }

    fn run(&mut self, packet: Option<&[u8]>, before: bool) -> Option<SpeechFrame> {
        let mut frame = [0.0; SPEECH_FRAME];
        let length = i32::try_from(packet.map_or(0, <[u8]>::len)).ok()?;
        let bytes = packet.map_or(std::ptr::null(), <[u8]>::as_ptr);
        // SAFETY: the packet is as long as is said here, or null for a missing one, and there is room for
        // as many samples as are allowed.
        let samples = unsafe {
            (self.speech.0.decode)(
                self.state.as_ptr(),
                bytes,
                length,
                frame.as_mut_ptr(),
                SPEECH_FRAME as c_int,
                c_int::from(before),
            )
        };
        (samples > 0).then_some(frame)
    }
}

impl Drop for SpeechDecoder {
    fn drop(&mut self) {
        // SAFETY: as for the encoder.
        unsafe { (self.speech.0.decoder_destroy)(self.state.as_ptr()) }
    }
}

/// Takes the echo of the loudspeaker, noise and rumble out of what the microphone hears, and evens out how
/// loud somebody speaks.
pub struct SpeechCleaner {
    speech: Speech,
    state: NonNull<c_void>,
}

// SAFETY: its header says that it may move between threads, and every use takes `&mut self`.
unsafe impl Send for SpeechCleaner {}

impl SpeechCleaner {
    /// Both at the same moment: what the loudspeaker plays, and what the microphone hears.
    pub fn clean(&mut self, played: &SpeechFrame, heard: &mut SpeechFrame) {
        // SAFETY: both have that many samples, and the borrows say that they do not overlap.
        let result = unsafe {
            (self.speech.0.clean)(
                self.state.as_ptr(),
                played.as_ptr(),
                heard.as_mut_ptr(),
                SPEECH_FRAME,
            )
        };
        // If it ever fails, `heard` stays as it was: an echo is better than silence.
        debug_assert_eq!(result, 0);
    }
}

impl Drop for SpeechCleaner {
    fn drop(&mut self) {
        // SAFETY: as for the encoder.
        unsafe { (self.speech.0.cleaner_free)(self.state.as_ptr()) }
    }
}
