//! Sound: from the bytes of a voice message to the loudspeaker. FFmpeg does the decoding.

mod player;
mod sound;

pub use player::{Output, Player, PlayerState, Unavailable};
pub use sound::{NotASound, Sound};
