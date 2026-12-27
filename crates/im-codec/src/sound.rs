use std::ffi::c_int;

/// Half an hour of speech. Longer ones would fill the memory.
const LONGEST: usize = 30 * 60 * 16_000;

unsafe extern "C" {
    fn im_sound_decode(
        bytes: *const u8,
        size: usize,
        most: usize,
        samples: *mut *mut f32,
        rate: *mut c_int,
    ) -> usize;
    fn im_sound_free(samples: *mut f32);
}

/// A whole recording in memory, one channel, between -1 and 1.
#[derive(Debug, PartialEq)]
pub struct Sound {
    pub rate: u32,
    pub samples: Vec<f32>,
}

/// Nothing that can be heard was found in the bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotASound;

impl Sound {
    /// Reads AAC or MP3, bare or in an MP4 file. What is damaged or comes after the limit is left
    /// out.
    pub fn decode(bytes: &[u8]) -> Result<Self, NotASound> {
        let (mut samples, mut rate) = (std::ptr::null_mut(), 0);
        // SAFETY: the bytes outlive the call, and both results are places to write to.
        let count = unsafe {
            im_sound_decode(
                bytes.as_ptr(),
                bytes.len(),
                LONGEST,
                &raw mut samples,
                &raw mut rate,
            )
        };
        let rate = u32::try_from(rate).unwrap_or(0);
        if count == 0 || samples.is_null() || rate == 0 {
            return Err(NotASound);
        }
        // SAFETY: that many samples were written there, and nobody else has them. They are freed
        // only after they were copied.
        let copied = unsafe {
            let copied = std::slice::from_raw_parts(samples, count).to_vec();
            im_sound_free(samples);
            copied
        };
        Ok(Self {
            rate,
            samples: copied,
        })
    }

    pub fn duration_ms(&self) -> u32 {
        let ms = self.samples.len() as u64 * 1000 / u64::from(self.rate.max(1));
        u32::try_from(ms).unwrap_or(u32::MAX)
    }

    /// How loud it is in so many equal parts, from 0 to 255 for the loudest.
    pub fn peaks(&self, count: usize) -> Vec<u8> {
        let size = self.samples.len().div_ceil(count.max(1)).max(1);
        let loud = |part: &[f32]| part.iter().fold(0.0_f32, |most, s| most.max(s.abs()));
        let peaks: Vec<_> = self.samples.chunks(size).map(loud).collect();
        // Noise is not drawn as if it were speech.
        let most = peaks.iter().copied().fold(0.02_f32, f32::max);
        let mut peaks: Vec<_> = peaks.iter().map(|p| (p / most * 255.0) as u8).collect();
        peaks.resize(count, 0);
        peaks
    }
}
