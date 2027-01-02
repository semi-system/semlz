//! Films, and sound: from the bytes of a voice message to the loudspeaker, and from the microphone to such bytes.
//! FFmpeg does the decoding and encoding. Calls have two libraries of their own, see `speech`.

mod camera;
mod coder;
mod devices;
mod film;
mod player;
mod recorder;
mod reel;
mod resample;
mod sight;
mod sound;
mod speech;
mod talk;
mod tape;
mod tempo;

use std::sync::{Mutex, MutexGuard, PoisonError};

pub use camera::{Camera, NoCamera, ScreenPlace, Taken, View};
pub use coder::{CodedPicture, NotCoded, OpenH264, Pace, PictureCoder, i420_size};
pub use devices::{DeviceKind, DeviceName, choose_device, chosen_device, devices, is_chosen};
pub use film::{Film, FilmFacts, FilmPicture, FilmState};
pub use player::{Output, Player, PlayerState, Unavailable};
pub use recorder::{NotEncoded, Recorder, RecorderState, Recording, has_microphone};
pub use reel::Reel;
pub use sight::{Sight, Unreadable};
pub use sound::{NotASound, Sound};
pub use speech::{
    NoSpeech, SPEECH_FRAME, SPEECH_RATE, Speech, SpeechCleaner, SpeechDecoder, SpeechEncoder,
    SpeechFrame,
};
pub use talk::{Found, Talk};
pub use tape::{NotKept, Tape};

/// Also after a panic of somebody who held it: what is inside is whole at every step.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
