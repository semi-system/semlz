//! The microphone and the loudspeaker during a call, both at once.

use std::collections::VecDeque;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use cpal::Stream;

use crate::devices::{DeviceKind, chosen_device, is_chosen};
use crate::player::{Gone, Mixer, open_output};
use crate::recorder::open_input;
use crate::resample::Resampler;
use crate::{Output, SPEECH_FRAME, SPEECH_RATE, Speech, SpeechCleaner, SpeechFrame, Unavailable};

/// How much may wait for the loudspeaker. The two sides never count time equally fast, so without a limit
/// the voice would come later and later.
const MOST_WAITING: usize = 6 * SPEECH_FRAME;
/// How much is left of it then.
const LEFT_WAITING: usize = 3 * SPEECH_FRAME;
/// How much has to be there before the loudspeaker begins, because neither side is quite regular.
const FIRST_WAITING: usize = 2 * SPEECH_FRAME;
/// If nobody has asked for so long, what was said before is not worth sending any more.
const MOST_HEARD: usize = 10 * SPEECH_FRAME;

/// Between the devices and the call. Everything here is at 16 kHz.
#[derive(Default)]
struct Line {
    /// What the loudspeaker plays next.
    to_play: VecDeque<f32>,
    /// Whether it has begun. When it runs out it waits again, instead of stumbling at every packet.
    is_playing: bool,
    /// What it has played, silence included, for as long as the microphone has not brought as much.
    played: VecDeque<f32>,
    heard: VecDeque<f32>,
    loudest: f32,
}

impl Line {
    fn play(&mut self, frame: &SpeechFrame) {
        self.to_play.extend(frame);
        if self.to_play.len() > MOST_WAITING {
            let over = self.to_play.len() - LEFT_WAITING;
            self.to_play.drain(..over);
        }
    }

    /// The loudspeaker wants one more.
    fn next_to_play(&mut self) -> f32 {
        self.is_playing = match self.to_play.len() {
            0 => false,
            waiting => self.is_playing || waiting >= FIRST_WAITING,
        };
        let sample = if self.is_playing {
            self.to_play.pop_front()
        } else {
            None
        };
        let sample = sample.unwrap_or(0.0);
        self.played.push_back(sample);
        sample
    }

    fn hear(&mut self, sample: f32) {
        self.heard.push_back(sample);
        self.loudest = self.loudest.max(sample.abs());
        if self.heard.len() > MOST_HEARD {
            self.heard.drain(..SPEECH_FRAME);
        }
        // Whatever the microphone brings later cannot be an echo of this any more.
        if self.played.len() > MOST_HEARD + SPEECH_FRAME {
            self.played.drain(..SPEECH_FRAME);
        }
    }

    /// 20 ms of both, if there are as many.
    fn take(&mut self) -> Option<(SpeechFrame, SpeechFrame)> {
        if self.heard.len() < SPEECH_FRAME {
            return None;
        }
        let mut heard = [0.0; SPEECH_FRAME];
        for (sample, taken) in heard.iter_mut().zip(self.heard.drain(..SPEECH_FRAME)) {
            *sample = taken;
        }
        // Without a loudspeaker, or before it has begun, it is silent.
        let mut played = [0.0; SPEECH_FRAME];
        let there = self.played.len().min(SPEECH_FRAME);
        for (sample, taken) in played.iter_mut().zip(self.played.drain(..there)) {
            *sample = taken;
        }
        Some((played, heard))
    }
}

/// What the loudspeaker takes from the line.
struct Ear(Arc<Mutex<Line>>);

impl Mixer for Ear {
    fn mix(&self, pairs: &mut [(f32, f32)]) {
        let mut line = lock(&self.0);
        for pair in pairs {
            let sample = line.next_to_play();
            *pair = (sample, sample);
        }
    }
}

/// One that is open.
struct Device {
    #[expect(dead_code, reason = "held for as long as it is wanted")]
    stream: Stream,
    gone: Gone,
    kind: DeviceKind,
    /// What was chosen when it was opened, which need not be what it is.
    choice: String,
}

impl Device {
    fn is_there(&self) -> bool {
        !self.gone.load(Relaxed)
    }

    fn is_wanted(&self) -> bool {
        self.is_there() && is_chosen(self.kind, &self.choice)
    }
}

/// What was found while looking for devices that are missing.
#[derive(Default)]
pub struct Found {
    microphone: Option<Device>,
    loudspeaker: Option<Device>,
}

/// Holds both devices until it is dropped. Either may be missing, come later or be exchanged: whoever talks
/// goes on, and hears or is heard as far as possible.
pub struct Talk {
    line: Arc<Mutex<Line>>,
    cleaner: SpeechCleaner,
    output: Output,
    found: Found,
    /// Up to when time has passed without a microphone.
    until: Instant,
    muted: bool,
}

/// Opens those that are wanted, as far as they are there. This takes a moment, and may make the system ask
/// the person.
fn look(line: &Arc<Mutex<Line>>, output: Output, wanted: (bool, bool)) -> Found {
    if output != Output::Loudspeaker {
        return Found::default();
    }
    let microphone = || {
        let (kind, gone) = (DeviceKind::Microphone, Gone::default());
        let choice = chosen_device(kind);
        let stream = open_input(&gone, |rate| {
            let line = line.clone();
            let mut resampler = Resampler::new(rate, SPEECH_RATE);
            move |samples: &[f32]| {
                let mut line = lock(&line);
                resampler.push(samples, |sample| line.hear(sample));
            }
        });
        let stream = stream.ok()?;
        Some(Device {
            stream,
            gone,
            kind,
            choice,
        })
    };
    let loudspeaker = || {
        let (kind, gone) = (DeviceKind::Loudspeaker, Gone::default());
        let choice = chosen_device(kind);
        let ear = Arc::new(Ear(line.clone()));
        let stream = open_output(output, SPEECH_RATE, ear, &gone).ok()?;
        Some(Device {
            stream,
            gone,
            kind,
            choice,
        })
    };
    Found {
        microphone: wanted.0.then(microphone).flatten(),
        loudspeaker: wanted.1.then(loudspeaker).flatten(),
    }
}

impl Talk {
    /// Takes a moment, and may make the system ask the person. Only fails if there is neither a microphone nor
    /// a loudspeaker.
    pub fn start(output: Output, speech: &Speech) -> Result<Self, Unavailable> {
        let line = Arc::new(Mutex::new(Line::default()));
        let cleaner = speech.cleaner().map_err(|_| Unavailable)?;
        let found = look(&line, output, (true, true));
        if output == Output::Loudspeaker
            && found.microphone.is_none()
            && found.loudspeaker.is_none()
        {
            return Err(Unavailable);
        }
        Ok(Self {
            line,
            cleaner,
            output,
            found,
            until: Instant::now(),
            muted: false,
        })
    }

    /// Whether anybody can hear us.
    pub fn has_microphone(&self) -> bool {
        self.output == Output::Nowhere
            || self.found.microphone.as_ref().is_some_and(Device::is_there)
    }

    /// Looks for what is missing or not wanted any more, if anything is. To be called on a thread that may wait, and what it returns goes
    /// to [`Self::take_over`].
    pub fn search(&self) -> Option<impl FnOnce() -> Found + Send + use<>> {
        let fits = |device: &Option<Device>| device.as_ref().is_some_and(Device::is_wanted);
        let wanted = (
            !fits(&self.found.microphone),
            !fits(&self.found.loudspeaker),
        );
        let (line, output) = (self.line.clone(), self.output);
        (output == Output::Loudspeaker && wanted != (false, false))
            .then_some(move || look(&line, output, wanted))
    }

    pub fn take_over(&mut self, found: Found) {
        if found.microphone.is_some() {
            log::info!("call: there is a microphone now");
            self.found.microphone = found.microphone;
        }
        if found.loudspeaker.is_some() {
            log::info!("call: there is a loudspeaker now");
            self.found.loudspeaker = found.loudspeaker;
        }
    }

    /// The next 20 ms from the other side. To be called as often as that.
    pub fn play(&mut self, frame: &SpeechFrame) {
        lock(&self.line).play(frame);
    }

    /// The next 20 ms that were said here, without echo and noise. To be asked until there are none left.
    pub fn take(&mut self) -> Option<SpeechFrame> {
        self.advance();
        let (played, mut heard) = lock(&self.line).take()?;
        self.cleaner.clean(&played, &mut heard);
        // It goes on learning the echo meanwhile.
        Some(if self.muted {
            [0.0; SPEECH_FRAME]
        } else {
            heard
        })
    }

    pub fn mute(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// The loudest since the last time somebody asked, from 0 to 255.
    pub fn level(&self) -> u8 {
        let loudest = std::mem::take(&mut lock(&self.line).loudest);
        if self.muted {
            0
        } else {
            (loudest * 255.0).clamp(0.0, 255.0) as u8
        }
    }

    /// Without a microphone time passes all the same, and the other side goes on getting something.
    fn advance(&mut self) {
        const FRAME: Duration = Duration::from_millis(20);
        if self.found.microphone.as_ref().is_some_and(Device::is_there) {
            self.until = Instant::now();
            return;
        }
        while self.until.elapsed() >= FRAME {
            self.until += FRAME;
            let mut line = lock(&self.line);
            for n in 0..SPEECH_FRAME {
                if self.output != Output::Loudspeaker {
                    line.next_to_play();
                }
                // Tests hear a quiet tone.
                let turn = n as f32 * 500.0 / SPEECH_RATE as f32 * std::f32::consts::TAU;
                let loud = if self.output == Output::Nowhere {
                    0.1
                } else {
                    0.0
                };
                line.hear(turn.sin() * loud);
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(value: f32) -> SpeechFrame {
        [value; SPEECH_FRAME]
    }

    #[test]
    fn what_was_played_belongs_to_what_was_heard_then() {
        let mut line = Line::default();
        line.play(&frame(0.5));
        assert!(
            line.next_to_play().abs() < f32::EPSILON,
            "one is not enough to begin with"
        );
        line.hear(0.0);
        line.play(&frame(0.25));
        line.played.clear();
        line.heard.clear();
        for n in 0..3 * SPEECH_FRAME {
            line.next_to_play();
            line.hear(n as f32);
        }
        let (played, heard) = line.take().unwrap();
        assert_eq!((played, heard[0]), (frame(0.5), 0.0));
        assert_eq!(line.take().unwrap().0, frame(0.25));
        let (played, heard) = line.take().unwrap();
        let begun = 2.0 * SPEECH_FRAME as f32;
        assert_eq!(
            (played, heard[0]),
            (frame(0.0), begun),
            "then there was nothing"
        );
        assert!(line.take().is_none());
    }

    #[test]
    fn a_slower_loudspeaker_does_not_fall_behind() {
        let mut line = Line::default();
        for n in 0..500 {
            line.play(&frame(n as f32));
            // It takes two in a hundred less than it should.
            for _ in 0..SPEECH_FRAME * 98 / 100 {
                line.next_to_play();
                line.hear(0.0);
            }
            assert!(line.to_play.len() <= MOST_WAITING);
            while line.take().is_some() {}
        }
        assert!(line.next_to_play() > 490.0, "it plays what came just now");
    }

    #[test]
    fn nothing_piles_up_if_nobody_asks() {
        let mut line = Line::default();
        for _ in 0..500 * SPEECH_FRAME {
            line.next_to_play();
            line.hear(0.0);
        }
        assert!(line.heard.len() <= MOST_HEARD && line.played.len() <= MOST_HEARD + SPEECH_FRAME);
    }

    #[test]
    fn without_devices_time_passes_all_the_same() {
        let speech = Speech::load().unwrap();
        let mut talk = Talk::start(Output::Nowhere, &speech).unwrap();
        let mut frames = 0;
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(300) {
            while let Some(frame) = talk.take() {
                assert!(frame.iter().all(|sample| sample.is_finite()));
                talk.play(&frame);
                frames += 1;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!((10..=16).contains(&frames), "{frames}");
        assert!(talk.level() > 0);
        talk.mute(true);
        std::thread::sleep(Duration::from_millis(45));
        assert_eq!(talk.take(), Some([0.0; SPEECH_FRAME]));
        assert_eq!(talk.level(), 0);
    }

    #[test]
    fn whoever_has_no_microphone_goes_on_in_silence() {
        let speech = Speech::load().unwrap();
        let mut talk = Talk::start(Output::Deaf, &speech).unwrap();
        assert!(!talk.has_microphone());
        std::thread::sleep(Duration::from_millis(45));
        assert!(
            talk.take().is_some(),
            "the other side goes on getting packets"
        );
        assert_eq!(talk.level(), 0);
    }
}
