use std::thread::sleep;
use std::time::Duration;

use im_codec::{NotEncoded, Output, Recorder, Recording, Sound};

fn tone(rate: u32, ms: u32) -> Recording {
    let samples = (0..rate * ms / 1000)
        .map(|at| {
            let turn = at as f32 * 440.0 / rate as f32 * std::f32::consts::TAU;
            (turn.sin() * 16_000.0) as i16
        })
        .collect();
    Recording { rate, samples }
}

#[test]
fn what_is_recorded_can_be_heard_again() {
    for rate in [8_000, 16_000, 44_100, 48_000] {
        let bytes = tone(rate, 2_000).encode().unwrap();
        assert!(
            bytes.starts_with(&[0xff, 0xf1]),
            "bare AAC, as the service wants"
        );
        assert!((4_000..20_000).contains(&bytes.len()), "{}", bytes.len());
        let sound = Sound::decode(&bytes).unwrap();
        assert_eq!(sound.rate, 16_000);
        let ms = sound.duration_ms();
        assert!((2_000..=2_200).contains(&ms), "{ms} ms from {rate} Hz");
        // A wave crosses zero twice.
        let part = &sound.samples[8_000..16_000];
        let crossings = part.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0));
        let crossings = crossings.count();
        assert!(
            (435..=445).contains(&crossings),
            "{crossings} in half a second"
        );
    }
}

#[test]
fn very_short_ones_and_nonsense_do_no_harm() {
    for count in [1, 2, 1023, 1024, 1025] {
        let recording = Recording {
            rate: 16_000,
            samples: vec![100; count],
        };
        assert!(recording.encode().is_ok(), "{count} samples");
    }
    let nothing = Recording {
        rate: 48_000,
        samples: Vec::new(),
    };
    assert_eq!(nothing.encode(), Err(NotEncoded));
    for rate in [0, 1, u32::MAX] {
        assert_eq!(
            Recording {
                rate,
                samples: vec![0; 100]
            }
            .encode(),
            Err(NotEncoded)
        );
    }
}

#[test]
fn it_is_started_watched_and_ended() {
    let recorder = Recorder::new(Output::Nowhere);
    assert!(!recorder.state().recording);
    assert_eq!(recorder.finish(), None);
    recorder.start().unwrap();
    sleep(Duration::from_millis(60));
    let state = recorder.state();
    assert!(state.recording && !state.full, "{state:?}");
    assert!(state.duration_ms >= 55 && state.level > 100, "{state:?}");
    let recording = recorder.finish().unwrap();
    assert!(recording.duration_ms() >= state.duration_ms);
    assert!(!recorder.state().recording);
    assert_eq!(recorder.finish(), None, "it is gone");

    recorder.start().unwrap();
    sleep(Duration::from_millis(10));
    recorder.cancel();
    assert_eq!((recorder.state().duration_ms, recorder.finish()), (0, None));
}
