use std::ffi::c_int;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};

use crate::devices::{DeviceKind, wanted_devices};
use crate::player::{Gone, notice};
use crate::{Output, Unavailable};

/// Nobody listens to more, and it is held in memory.
const LONGEST_S: usize = 5 * 60;
const TEST_RATE: u32 = 16_000;

unsafe extern "C" {
    fn im_voice_encode(
        samples: *const i16,
        count: usize,
        rate: c_int,
        bytes: *mut *mut u8,
    ) -> usize;
    fn im_voice_free(bytes: *mut u8);
}

/// What came from a microphone, one channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recording {
    pub rate: u32,
    pub samples: Vec<i16>,
}

/// The encoder refused it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotEncoded;

impl Recording {
    pub fn duration_ms(&self) -> u32 {
        milliseconds(self.samples.len(), self.rate)
    }

    /// As a voice message: AAC at 16 kHz. Takes a moment.
    pub fn encode(&self) -> Result<Vec<u8>, NotEncoded> {
        let mut bytes = std::ptr::null_mut();
        let rate = c_int::try_from(self.rate).map_err(|_| NotEncoded)?;
        // SAFETY: the samples outlive the call, and the result is a place to write to.
        let size = unsafe {
            im_voice_encode(
                self.samples.as_ptr(),
                self.samples.len(),
                rate,
                &raw mut bytes,
            )
        };
        if size == 0 || bytes.is_null() {
            return Err(NotEncoded);
        }
        // SAFETY: that many bytes were written there, and nobody else has them. They are freed
        // only after they were copied.
        let copied = unsafe {
            let copied = std::slice::from_raw_parts(bytes, size).to_vec();
            im_voice_free(bytes);
            copied
        };
        Ok(copied)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecorderState {
    pub recording: bool,
    pub duration_ms: u32,
    /// The loudest since the last time somebody asked, from 0 to 255.
    pub level: u8,
    /// Nothing more is taken in, because it is long enough.
    pub full: bool,
}

/// Takes in one recording at a time. The microphone is only held meanwhile.
pub struct Recorder {
    source: Output,
    taken: Arc<Mutex<Taken>>,
    device: Mutex<Option<Device>>,
}

enum Device {
    /// Ends when it is dropped.
    #[expect(dead_code, reason = "held for as long as it records")]
    Stream(Stream),
    /// A tone, up to now.
    Clock(Instant),
}

#[derive(Default)]
struct Taken {
    rate: u32,
    samples: Vec<i16>,
    loudest: u16,
}

impl Taken {
    fn is_full(&self) -> bool {
        self.samples.len() >= LONGEST_S * self.rate as usize
    }

    fn take(&mut self, sample: i16) {
        if !self.is_full() {
            self.samples.push(sample);
            self.loudest = self.loudest.max(sample.unsigned_abs());
        }
    }
}

impl Recorder {
    /// Instead of a microphone, `Output::Nowhere` hears a tone.
    pub fn new(source: Output) -> Self {
        Self {
            source,
            taken: Arc::default(),
            device: Mutex::default(),
        }
    }

    /// Begins anew. Takes a moment, and may make the system ask the person.
    pub fn start(&self) -> Result<(), Unavailable> {
        self.cancel();
        let device = match self.source {
            Output::Deaf => return Err(Unavailable),
            Output::Nowhere => {
                lock(&self.taken).rate = TEST_RATE;
                Device::Clock(Instant::now())
            }
            Output::Loudspeaker => {
                let taken = self.taken.clone();
                Device::Stream(open_input(&Gone::default(), |rate| {
                    let taken = taken.clone();
                    lock(&taken).rate = rate;
                    move |heard: &[f32]| {
                        let mut taken = lock(&taken);
                        for sample in heard {
                            taken.take((sample * f32::from(i16::MAX)) as i16);
                        }
                    }
                })?)
            }
        };
        *lock(&self.device) = Some(device);
        Ok(())
    }

    /// To be asked for several times a second meanwhile.
    pub fn state(&self) -> RecorderState {
        self.advance();
        let recording = lock(&self.device).is_some();
        let mut taken = lock(&self.taken);
        RecorderState {
            recording,
            duration_ms: milliseconds(taken.samples.len(), taken.rate),
            level: u8::try_from(std::mem::take(&mut taken.loudest) / 128).unwrap_or(u8::MAX),
            full: recording && taken.is_full(),
        }
    }

    /// Ends it. `None` if nothing was recorded.
    pub fn finish(&self) -> Option<Recording> {
        self.advance();
        *lock(&self.device) = None;
        let Taken { rate, samples, .. } = std::mem::take(&mut *lock(&self.taken));
        (!samples.is_empty()).then_some(Recording { rate, samples })
    }

    /// Ends it and forgets what was said.
    pub fn cancel(&self) {
        *lock(&self.device) = None;
        *lock(&self.taken) = Taken::default();
    }

    /// Hears the tone up to now where there is no microphone.
    fn advance(&self) {
        if let Some(Device::Clock(since)) = lock(&self.device).as_ref() {
            let mut taken = lock(&self.taken);
            let wanted = since.elapsed().as_millis() as usize * TEST_RATE as usize / 1000;
            for at in taken.samples.len()..wanted.min(LONGEST_S * TEST_RATE as usize) {
                let turn = at as f32 * 440.0 / TEST_RATE as f32 * std::f32::consts::TAU;
                taken.take((turn.sin() * 16_000.0) as i16);
            }
        }
    }
}

fn milliseconds(samples: usize, rate: u32) -> u32 {
    u32::try_from(samples as u64 * 1000 / u64::from(rate.max(1))).unwrap_or(u32::MAX)
}

/// Whether there is one at all. It may still refuse to be opened.
pub fn has_microphone(output: Output) -> bool {
    match output {
        Output::Loudspeaker => wanted_devices(DeviceKind::Microphone).next().is_some(),
        Output::Nowhere => true,
        Output::Deaf => false,
    }
}

/// Opens the microphone. `listener` gets its rate and returns what is to be done with every piece of sound, which
/// is one channel. It ends when the stream is dropped.
pub(crate) fn open_input<F>(gone: &Gone, listener: impl Fn(u32) -> F) -> Result<Stream, Unavailable>
where
    F: FnMut(&[f32]) + Send + 'static,
{
    wanted_devices(DeviceKind::Microphone)
        .find_map(|device| open_device(&device, gone.clone(), &listener).ok())
        .ok_or(Unavailable)
}

fn open_device<F>(
    device: &cpal::Device,
    gone: Gone,
    listener: impl Fn(u32) -> F,
) -> Result<Stream, Unavailable>
where
    F: FnMut(&[f32]) + Send + 'static,
{
    let unavailable = |error: cpal::Error| {
        log::info!("no microphone: {error}");
        Unavailable
    };
    let config = device.default_input_config().map_err(unavailable)?;
    let format = config.sample_format();
    let config = StreamConfig::from(config);
    let hear = listener(config.sample_rate);
    let stream = match format {
        SampleFormat::F32 => stream::<f32>(device, config, gone, hear),
        SampleFormat::I16 => stream::<i16>(device, config, gone, hear),
        SampleFormat::I32 => stream::<i32>(device, config, gone, hear),
        SampleFormat::U16 => stream::<u16>(device, config, gone, hear),
        SampleFormat::U8 => stream::<u8>(device, config, gone, hear),
        other => {
            log::info!("no microphone: the device gives {other}");
            return Err(Unavailable);
        }
    };
    let stream = stream.map_err(unavailable)?;
    stream.play().map_err(unavailable)?;
    Ok(stream)
}

fn stream<T: SizedSample>(
    device: &cpal::Device,
    config: StreamConfig,
    gone: Gone,
    mut hear: impl FnMut(&[f32]) + Send + 'static,
) -> Result<Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    let mut mixed: Vec<f32> = Vec::new();
    device.build_input_stream(
        config,
        move |heard: &[T], _: &cpal::InputCallbackInfo| {
            mixed.clear();
            mixed.extend(heard.chunks_exact(channels).map(|frame| {
                let sum: f32 = frame.iter().map(|s| f32::from_sample(*s)).sum();
                sum / channels as f32
            }));
            hear(&mixed);
        },
        move |error| {
            log::info!("microphone: {error}");
            notice(&gone, &error);
        },
        None,
    )
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
