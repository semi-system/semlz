//! The audio processing of WebRTC, as a dynamic library with an interface for C: see `include/webrtc.h`.

use std::ffi::c_int;
use std::panic::{AssertUnwindSafe, catch_unwind};

use sonora::config::{EchoCanceller, GainController2, HighPassFilter, NoiseSuppression};
use sonora::{AudioProcessing, Config, StreamConfig};

const INTERFACE: c_int = 1;
const RATE: u32 = 16_000;
/// 10 ms, which is what it wants at once.
const STEP: usize = 160;

pub struct Cleaner(AudioProcessing);

impl Default for Cleaner {
    fn default() -> Self {
        let config = Config {
            echo_canceller: Some(EchoCanceller::default()),
            noise_suppression: Some(NoiseSuppression::default()),
            high_pass_filter: Some(HighPassFilter::default()),
            gain_controller2: Some(GainController2::default()),
            ..Config::default()
        };
        let form = StreamConfig::new(RATE, 1);
        let built = AudioProcessing::builder().config(config);
        Self(built.capture_config(form).render_config(form).build())
    }
}

impl Cleaner {
    /// Whether it was done. Otherwise `heard` is as it was.
    pub fn clean(&mut self, played: &[f32], heard: &mut [f32]) -> bool {
        let (played, rest) = played.as_chunks::<STEP>();
        if !rest.is_empty() || played.len() * STEP != heard.len() {
            return false;
        }
        let mut clean = vec![0.0; heard.len()];
        let mut nothing = [0.0; STEP];
        let steps = played.iter().zip(heard.as_chunks::<STEP>().0);
        for ((played, heard), clean) in steps.zip(clean.as_chunks_mut::<STEP>().0) {
            let known = self.0.process_render_f32(&[played], &mut [&mut nothing]);
            let done = self.0.process_capture_f32(&[heard], &mut [clean]);
            if known.is_err() || done.is_err() {
                return false;
            }
        }
        heard.copy_from_slice(&clean);
        true
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn webrtc_interface() -> c_int {
    INTERFACE
}

#[unsafe(no_mangle)]
pub extern "C" fn webrtc_cleaner_new() -> *mut Cleaner {
    catch_unwind(|| Box::into_raw(Box::default())).unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `cleaner` comes from `webrtc_cleaner_new`, was not freed and is not in use elsewhere. Both sounds have
/// that many samples and do not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn webrtc_cleaner_clean(
    cleaner: *mut Cleaner,
    played: *const f32,
    heard: *mut f32,
    samples: usize,
) -> c_int {
    if cleaner.is_null() || played.is_null() || heard.is_null() {
        return -1;
    }
    // SAFETY: as the caller promises.
    let (cleaner, played, heard) = unsafe {
        (
            &mut *cleaner,
            std::slice::from_raw_parts(played, samples),
            std::slice::from_raw_parts_mut(heard, samples),
        )
    };
    // Nothing may unwind into a program written in another language.
    let done = catch_unwind(AssertUnwindSafe(|| cleaner.clean(played, heard)));
    if done.unwrap_or(false) { 0 } else { -1 }
}

/// # Safety
/// `cleaner` is null, or comes from `webrtc_cleaner_new` and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn webrtc_cleaner_free(cleaner: *mut Cleaner) {
    if !cleaner.is_null() {
        // SAFETY: as the caller promises.
        let cleaner = unsafe { Box::from_raw(cleaner) };
        let _ = catch_unwind(AssertUnwindSafe(|| drop(cleaner)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_can_be_used_from_c() {
        assert_eq!(webrtc_interface(), INTERFACE);
        let header = include_str!("../include/webrtc.h");
        assert!(header.contains(&format!("#define WEBRTC_INTERFACE {INTERFACE}\n")));
        let cleaner = webrtc_cleaner_new();
        assert!(!cleaner.is_null());
        let played = [0.1; 320];
        let mut heard = [0.1; 320];
        // SAFETY: everything is as large as is said, and the cleaner is used only here.
        unsafe {
            assert_eq!(
                webrtc_cleaner_clean(cleaner, played.as_ptr(), heard.as_mut_ptr(), 320),
                0
            );
            assert!(heard.iter().all(|sample| sample.is_finite()));
            let before = heard;
            assert_eq!(
                webrtc_cleaner_clean(cleaner, played.as_ptr(), heard.as_mut_ptr(), 319),
                -1
            );
            assert_eq!(
                webrtc_cleaner_clean(cleaner, std::ptr::null(), heard.as_mut_ptr(), 320),
                -1
            );
            assert_eq!(heard, before);
            webrtc_cleaner_free(cleaner);
            webrtc_cleaner_free(std::ptr::null_mut());
        }
    }
}
