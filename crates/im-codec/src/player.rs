use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

use crate::Sound;
use crate::devices::{DeviceKind, wanted_devices};
use crate::resample::Resampler;

/// Where the sound goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Loudspeaker,
    /// Nobody hears it, but time passes. For tests.
    Nowhere,
    /// The same without a microphone. For tests.
    Deaf,
}

/// There is no loudspeaker, or it cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unavailable;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerState {
    /// What was given to `play`, or empty if there is nothing.
    pub name: String,
    pub playing: bool,
    pub position_ms: u32,
    pub duration_ms: u32,
}

/// Plays one sound at a time. The device is only held while something is heard.
pub struct Player {
    output: Output,
    track: Arc<Mutex<Option<Track>>>,
    device: Mutex<Option<Device>>,
}

enum Device {
    /// Ends when it is dropped.
    #[expect(dead_code, reason = "held for as long as it plays")]
    Stream(Stream),
    /// Until when time has passed.
    Clock(Instant),
}

struct Track {
    name: String,
    sound: Arc<Sound>,
    /// In samples of the sound.
    place: f64,
    playing: bool,
}

impl Track {
    /// Writes what is heard next, for a device of this rate, and stops at the end.
    fn fill(&mut self, rate: u32, mut write: impl FnMut(f32)) -> bool {
        let samples = &self.sound.samples;
        let at = self.place as usize;
        if !self.playing || at >= samples.len() {
            self.playing = false;
            write(0.0);
            return false;
        }
        let next = samples.get(at + 1).copied().unwrap_or(0.0);
        let between = self.place.fract() as f32;
        write(samples[at] + (next - samples[at]) * between);
        self.place += f64::from(self.sound.rate) / f64::from(rate.max(1));
        true
    }

    fn at_end(&self) -> bool {
        self.place as usize >= self.sound.samples.len()
    }
}

impl Player {
    pub fn new(output: Output) -> Self {
        Self {
            output,
            track: Arc::default(),
            device: Mutex::default(),
        }
    }

    /// Starts from the beginning, in place of whatever was playing.
    pub fn play(&self, name: &str, sound: Arc<Sound>) -> Result<(), Unavailable> {
        *lock(&self.track) = Some(Track {
            name: name.to_owned(),
            sound,
            place: 0.0,
            playing: false,
        });
        self.resume()
    }

    /// From where it stands, or from the beginning if it has ended. Without a sound, does nothing.
    pub fn resume(&self) -> Result<(), Unavailable> {
        {
            let mut track = lock(&self.track);
            let Some(track) = track.as_mut() else {
                return Ok(());
            };
            if track.at_end() {
                track.place = 0.0;
            }
            track.playing = true;
        }
        match self.open() {
            Ok(device) => {
                *lock(&self.device) = Some(device);
                Ok(())
            }
            Err(Unavailable) => {
                self.pause();
                Err(Unavailable)
            }
        }
    }

    /// The sound, if it is the one with this name.
    pub fn holds(&self, name: &str) -> Option<Arc<Sound>> {
        let track = lock(&self.track);
        let track = track.as_ref().filter(|track| track.name == name);
        track.map(|track| track.sound.clone())
    }

    pub fn pause(&self) {
        self.advance();
        if let Some(track) = lock(&self.track).as_mut() {
            track.playing = false;
        }
        *lock(&self.device) = None;
    }

    pub fn seek(&self, position_ms: u32) {
        self.advance();
        if let Some(track) = lock(&self.track).as_mut() {
            let place = f64::from(position_ms) * f64::from(track.sound.rate) / 1000.0;
            track.place = place.min(track.sound.samples.len() as f64);
        }
    }

    pub fn stop(&self) {
        *lock(&self.device) = None;
        *lock(&self.track) = None;
    }

    /// To be asked for now and then while something plays: this also gives the device back when
    /// the sound has ended.
    pub fn state(&self) -> PlayerState {
        self.advance();
        let state = match lock(&self.track).as_ref() {
            None => PlayerState::default(),
            Some(track) => {
                let ms = track.place * 1000.0 / f64::from(track.sound.rate.max(1));
                let duration_ms = track.sound.duration_ms();
                PlayerState {
                    name: track.name.clone(),
                    playing: track.playing,
                    position_ms: (ms as u32).min(duration_ms),
                    duration_ms,
                }
            }
        };
        if !state.playing {
            *lock(&self.device) = None;
        }
        state
    }

    /// Lets time pass where there is no device that does.
    fn advance(&self) {
        if let Some(Device::Clock(until)) = lock(&self.device).as_mut()
            && let Some(track) = lock(&self.track).as_mut()
        {
            let passed = until.elapsed().as_secs_f64();
            *until = Instant::now();
            let samples = (passed * f64::from(track.sound.rate)) as usize;
            for _ in 0..samples {
                if !track.fill(track.sound.rate, |_| {}) {
                    break;
                }
            }
        }
    }

    fn open(&self) -> Result<Device, Unavailable> {
        if self.output != Output::Loudspeaker {
            return Ok(Device::Clock(Instant::now()));
        }
        let tape = Tape {
            track: self.track.clone(),
            rate: default_rate(self.output).ok_or(Unavailable)?,
        };
        let rate = tape.rate;
        open_output(self.output, rate, Arc::new(tape), &Gone::default()).map(Device::Stream)
    }
}

/// What a [`Player`] lets the device hear.
struct Tape {
    track: Arc<Mutex<Option<Track>>>,
    rate: u32,
}

impl Mixer for Tape {
    fn mix(&self, pairs: &mut [(f32, f32)]) {
        // The other side only holds this for an instant.
        if let Some(track) = lock(&self.track).as_mut() {
            for pair in pairs {
                track.fill(self.rate, |sample| *pair = (sample, sample));
            }
        }
    }
}

/// Something that can be heard.
pub(crate) trait Mixer: Send + Sync + 'static {
    /// Writes what is heard next, left and right, into the pairs, which are silent before.
    fn mix(&self, pairs: &mut [(f32, f32)]);
}

/// Samples per second of the loudspeaker, if there is one.
pub(crate) fn default_rate(output: Output) -> Option<u32> {
    if output != Output::Loudspeaker {
        return None;
    }
    let device = wanted_devices(DeviceKind::Loudspeaker).next()?;
    Some(device.default_output_config().ok()?.sample_rate())
}

/// Lets what is mixed at one rate be heard at another.
struct Fitted {
    mixer: Arc<dyn Mixer>,
    kept: Mutex<Kept>,
}

struct Kept {
    left: Resampler,
    right: Resampler,
    /// Made, but not taken by the device yet.
    ready: (VecDeque<f32>, VecDeque<f32>),
}

impl Fitted {
    fn new(mixer: Arc<dyn Mixer>, from: u32, to: u32) -> Self {
        let kept = Kept {
            left: Resampler::new(from, to),
            right: Resampler::new(from, to),
            ready: Default::default(),
        };
        Self {
            mixer,
            kept: Mutex::new(kept),
        }
    }
}

impl Mixer for Fitted {
    fn mix(&self, pairs: &mut [(f32, f32)]) {
        // Not more than needed is asked for, because what comes next may still change.
        const PIECE: usize = 32;
        let Kept { left, right, ready } = &mut *lock(&self.kept);
        for pair in pairs {
            while ready.0.is_empty() {
                let mut piece = [(0.0, 0.0); PIECE];
                self.mixer.mix(&mut piece);
                left.push(&piece.map(|pair| pair.0), |sample| {
                    ready.0.push_back(sample)
                });
                right.push(&piece.map(|pair| pair.1), |sample| {
                    ready.1.push_back(sample);
                });
            }
            *pair = (
                ready.0.pop_front().unwrap_or(0.0),
                ready.1.pop_front().unwrap_or(0.0),
            );
        }
    }
}

/// Set once a device is gone, or is not the one that the person has chosen any more.
pub(crate) type Gone = Arc<AtomicBool>;

/// Errors also tell of sound that stumbled, which means nothing.
pub(crate) fn notice(gone: &Gone, error: &cpal::Error) {
    if matches!(
        error.kind(),
        ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated
    ) {
        gone.store(true, Relaxed);
    }
}

/// Lets what is mixed at this rate be heard until the stream is dropped.
pub(crate) fn open_output(
    output: Output,
    rate: u32,
    mixer: Arc<dyn Mixer>,
    gone: &Gone,
) -> Result<Stream, Unavailable> {
    if output != Output::Loudspeaker {
        return Err(Unavailable);
    }
    wanted_devices(DeviceKind::Loudspeaker)
        .find_map(|device| open_device(&device, rate, mixer.clone(), gone.clone()).ok())
        .ok_or(Unavailable)
}

fn open_device(
    device: &cpal::Device,
    rate: u32,
    mixer: Arc<dyn Mixer>,
    gone: Gone,
) -> Result<Stream, Unavailable> {
    let unavailable = |error: cpal::Error| {
        log::info!("no sound: {error}");
        Unavailable
    };
    let config = device.default_output_config().map_err(unavailable)?;
    let format = config.sample_format();
    let config = StreamConfig::from(config);
    let mixer = if config.sample_rate == rate {
        mixer
    } else {
        Arc::new(Fitted::new(mixer, rate, config.sample_rate))
    };
    let stream = match format {
        SampleFormat::F32 => stream::<f32>(device, config, mixer, gone),
        SampleFormat::I16 => stream::<i16>(device, config, mixer, gone),
        SampleFormat::I32 => stream::<i32>(device, config, mixer, gone),
        SampleFormat::U16 => stream::<u16>(device, config, mixer, gone),
        SampleFormat::U8 => stream::<u8>(device, config, mixer, gone),
        other => {
            log::info!("no sound: the device wants {other}");
            return Err(Unavailable);
        }
    };
    let stream = stream.map_err(unavailable)?;
    stream.play().map_err(unavailable)?;
    Ok(stream)
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    mixer: Arc<dyn Mixer>,
    gone: Gone,
) -> Result<Stream, cpal::Error> {
    let channels = usize::from(config.channels.max(1));
    // Pairs are written into this first, so that the mixer need not know what the device takes.
    let mut pairs: Vec<(f32, f32)> = Vec::new();
    device.build_output_stream(
        config,
        move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
            pairs.clear();
            pairs.resize(out.len() / channels, (0.0, 0.0));
            mixer.mix(&mut pairs);
            for (frame, (left, right)) in out.chunks_mut(channels).zip(&pairs) {
                if let [one] = frame {
                    *one = T::from_sample(f32::midpoint(*left, *right));
                    continue;
                }
                for (channel, sample) in frame.iter_mut().enumerate() {
                    *sample = T::from_sample(match channel {
                        0 => *left,
                        1 => *right,
                        _ => 0.0,
                    });
                }
            }
        },
        move |error| {
            log::info!("sound: {error}");
            notice(&gone, &error);
        },
        None,
    )
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::thread::sleep;
    use std::time::Duration;

    use super::*;

    /// Louder on the left, for the first so many pairs.
    struct Uneven(Mutex<usize>);

    impl Mixer for Uneven {
        fn mix(&self, pairs: &mut [(f32, f32)]) {
            let mut left = lock(&self.0);
            for pair in pairs {
                if *left > 0 {
                    *left -= 1;
                    *pair = (0.5, 0.25);
                }
            }
        }
    }

    #[test]
    fn a_loudspeaker_of_any_rate_plays_all_of_it() {
        for rate in [48_000, 44_100, 16_000, 8_000] {
            let fitted = Fitted::new(Arc::new(Uneven(Mutex::new(16_000))), 16_000, rate);
            let mut heard = Vec::new();
            for _ in 0..120 {
                let mut pairs = vec![(0.0, 0.0); rate as usize / 100];
                fitted.mix(&mut pairs);
                heard.extend(pairs);
            }
            let (left, right) = heard[rate as usize / 2];
            assert!((left - 0.5).abs() < 0.01 && (right - 0.25).abs() < 0.01);
            let loud = heard.iter().filter(|pair| pair.0 > 0.25).count();
            assert!(loud.abs_diff(rate as usize) < 10, "{rate}: {loud}");
        }
    }

    fn sound(ms: usize) -> Arc<Sound> {
        Arc::new(Sound {
            rate: 8000,
            samples: vec![0.5; 8 * ms],
        })
    }

    fn track(samples: &[f32], rate: u32) -> Track {
        Track {
            name: String::new(),
            sound: Arc::new(Sound {
                rate,
                samples: samples.to_vec(),
            }),
            place: 0.0,
            playing: true,
        }
    }

    #[test]
    fn a_faster_device_hears_the_same_melody() {
        let mut track = track(&[0.0, 1.0, 0.0], 8000);
        let mut heard = Vec::new();
        while track.fill(16_000, |sample| heard.push(sample)) {}
        assert_eq!(heard, [0.0, 0.5, 1.0, 0.5, 0.0, 0.0, 0.0]);
        assert!(!track.playing, "it stops by itself");
    }

    #[test]
    fn it_can_be_paused_moved_and_heard_again() {
        let player = Player::new(Output::Nowhere);
        assert_eq!(player.state(), PlayerState::default());
        player.play("a", sound(60_000)).unwrap();
        sleep(Duration::from_millis(30));
        let state = player.state();
        assert!(state.playing && state.position_ms >= 25, "{state:?}");
        assert_eq!((&*state.name, state.duration_ms), ("a", 60_000));

        player.pause();
        player.seek(30_000);
        sleep(Duration::from_millis(20));
        let state = player.state();
        assert_eq!((state.playing, state.position_ms), (false, 30_000));
        player.seek(90_000);
        assert_eq!(player.state().position_ms, 60_000, "not beyond the end");
        player.resume().unwrap();
        assert!(
            player.state().position_ms < 5_000,
            "from the beginning again"
        );
        player.stop();
        assert_eq!(player.state().name, "");
    }

    #[test]
    fn the_end_is_noticed_and_the_device_given_back() {
        let player = Player::new(Output::Nowhere);
        player.play("a", sound(10)).unwrap();
        sleep(Duration::from_millis(30));
        let state = player.state();
        assert_eq!((state.playing, state.position_ms), (false, 10));
        assert!(lock(&player.device).is_none());
    }
}
