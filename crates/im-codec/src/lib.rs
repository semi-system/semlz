//! Films, and sound: from the bytes of a voice message to the loudspeaker, and from the microphone to such bytes.
//! FFmpeg does the decoding and encoding. Calls have libopus and an echo canceller instead.

mod film;
mod player;
mod recorder;
mod sound;
mod speech;

pub use film::{Film, FilmFacts, FilmPicture, FilmState};
pub use player::{Output, Player, PlayerState, Unavailable};
pub use recorder::{NotEncoded, Recorder, RecorderState, Recording};
pub use sound::{NotASound, Sound};
pub use speech::{
    NoCodec, SPEECH_FRAME, SPEECH_RATE, SpeechCleaner, SpeechDecoder, SpeechEncoder, SpeechFrame,
};
