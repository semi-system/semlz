//! Films, and sound: from the bytes of a voice message to the loudspeaker, and from the microphone to such bytes.
//! FFmpeg does the decoding and encoding.

mod film;
mod player;
mod recorder;
mod sound;

pub use film::{Film, FilmFacts, FilmPicture, FilmState};
pub use player::{Output, Player, PlayerState, Unavailable};
pub use recorder::{NotEncoded, Recorder, RecorderState, Recording};
pub use sound::{NotASound, Sound};
