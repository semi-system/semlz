//! Speech during a call: packed into Opus and out of it again, and freed of the echo of the loudspeaker and
//! of the noise in the room. Everything is one channel at 16 kHz.

use std::ffi::c_int;
use std::ptr::NonNull;

use opusic_sys as opus;
use sonora::config::{EchoCanceller, GainController2, HighPassFilter, NoiseSuppression};
use sonora::{AudioProcessing, Config, StreamConfig};

pub const SPEECH_RATE: u32 = 16_000;
/// 20 ms, which is what one packet holds.
pub const SPEECH_FRAME: usize = 320;
/// 10 ms, which is what the echo is removed from at once.
const HALF: usize = SPEECH_FRAME / 2;

pub type SpeechFrame = [f32; SPEECH_FRAME];

/// Enough for speech that is as clear as in the official client.
const BITS_PER_SECOND: c_int = 24_000;
/// Nothing that we send may be cut into pieces on its way.
const LARGEST: usize = 1000;
/// Of at most 10. The highest is hardly better for speech.
const EFFORT: c_int = 8;

/// There was no memory for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoCodec;

pub struct SpeechEncoder(NonNull<opus::OpusEncoder>);

// SAFETY: it is plain memory that belongs to nobody else, and every use takes `&mut self`.
unsafe impl Send for SpeechEncoder {}

impl SpeechEncoder {
    pub fn new() -> Result<Self, NoCodec> {
        let mut error = 0;
        // SAFETY: `error` outlives the call.
        let state = unsafe {
            opus::opus_encoder_create(
                SPEECH_RATE.cast_signed(),
                1,
                opus::OPUS_APPLICATION_VOIP,
                &raw mut error,
            )
        };
        let encoder = NonNull::new(state).map(Self).ok_or(NoCodec)?;
        for (what, value) in [
            (opus::OPUS_SET_BITRATE_REQUEST, BITS_PER_SECOND),
            (opus::OPUS_SET_COMPLEXITY_REQUEST, EFFORT),
            (opus::OPUS_SET_SIGNAL_REQUEST, opus::OPUS_SIGNAL_VOICE),
            // Every packet has a rough copy of the one before it, if some get lost.
            (opus::OPUS_SET_INBAND_FEC_REQUEST, 1),
        ] {
            encoder.set(what, value);
        }
        Ok(encoder)
    }

    fn set(&self, what: c_int, value: c_int) {
        // SAFETY: all of these requests take exactly one number.
        let result = unsafe { opus::opus_encoder_ctl(self.0.as_ptr(), what, value) };
        debug_assert_eq!(result, opus::OPUS_OK, "request {what}");
    }

    /// How many of a hundred packets get lost on their way. The more, the better the copies.
    pub fn expect_loss(&mut self, percent: u8) {
        self.set(
            opus::OPUS_SET_PACKET_LOSS_PERC_REQUEST,
            c_int::from(percent.min(100)),
        );
    }

    pub fn encode(&mut self, frame: &SpeechFrame) -> Vec<u8> {
        let mut packet = vec![0; LARGEST];
        // SAFETY: both places are as large as is said here.
        let length = unsafe {
            opus::opus_encode_float(
                self.0.as_ptr(),
                frame.as_ptr(),
                SPEECH_FRAME as c_int,
                packet.as_mut_ptr(),
                LARGEST as c_int,
            )
        };
        packet.truncate(usize::try_from(length).unwrap_or(0));
        packet
    }
}

impl Drop for SpeechEncoder {
    fn drop(&mut self) {
        // SAFETY: it was created by the function that belongs to this one, and is not used again.
        unsafe { opus::opus_encoder_destroy(self.0.as_ptr()) }
    }
}

pub struct SpeechDecoder(NonNull<opus::OpusDecoder>);

// SAFETY: as for the encoder.
unsafe impl Send for SpeechDecoder {}

impl SpeechDecoder {
    pub fn new() -> Result<Self, NoCodec> {
        let mut error = 0;
        // SAFETY: `error` outlives the call.
        let state =
            unsafe { opus::opus_decoder_create(SPEECH_RATE.cast_signed(), 1, &raw mut error) };
        NonNull::new(state).map(Self).ok_or(NoCodec)
    }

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
        let length = c_int::try_from(packet.map_or(0, <[u8]>::len)).ok()?;
        let bytes = packet.map_or(std::ptr::null(), <[u8]>::as_ptr);
        // SAFETY: the packet is as long as is said here, or null for a missing one, and there is room for
        // as many samples as are allowed.
        let samples = unsafe {
            opus::opus_decode_float(
                self.0.as_ptr(),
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
        unsafe { opus::opus_decoder_destroy(self.0.as_ptr()) }
    }
}

/// Takes the echo of the loudspeaker, noise and rumble out of what the microphone hears, and evens out how
/// loud somebody speaks.
pub struct SpeechCleaner(AudioProcessing);

impl Default for SpeechCleaner {
    fn default() -> Self {
        let config = Config {
            echo_canceller: Some(EchoCanceller::default()),
            noise_suppression: Some(NoiseSuppression::default()),
            high_pass_filter: Some(HighPassFilter::default()),
            gain_controller2: Some(GainController2::default()),
            ..Config::default()
        };
        let form = StreamConfig::new(SPEECH_RATE, 1);
        let built = AudioProcessing::builder().config(config);
        Self(built.capture_config(form).render_config(form).build())
    }
}

impl SpeechCleaner {
    /// Both at the same moment: what the loudspeaker plays, and what the microphone hears.
    pub fn clean(&mut self, played: &SpeechFrame, heard: &mut SpeechFrame) {
        let mut nothing = [0.0; HALF];
        let (halves, _) = played.as_chunks::<HALF>();
        for (played, heard) in halves.iter().zip(heard.as_chunks_mut::<HALF>().0) {
            let mut clean = [0.0; HALF];
            let known = self.0.process_render_f32(&[played], &mut [&mut nothing]);
            let done = self.0.process_capture_f32(&[heard], &mut [&mut clean]);
            // Neither can fail with frames of this size. If it did, an echo is better than silence.
            if known.is_ok() && done.is_ok() {
                heard.copy_from_slice(&clean);
            }
        }
    }
}
