//! What is said and seen in a call can be kept and played.

mod common;

use common::{library, picture};
use im_codec::{Film, FilmFacts, NotKept, Output, Pace, SPEECH_FRAME, Sound, SpeechFrame, Tape};

fn tone(pitch: f32, turn: usize, loud: f32) -> SpeechFrame {
    std::array::from_fn(|n| {
        let at = (turn * SPEECH_FRAME + n) as f32 / 16_000.0;
        (at * pitch * std::f32::consts::TAU).sin() * loud
    })
}

/// How much of a pitch there is.
fn share(samples: &[f32], rate: f32, pitch: f32) -> f32 {
    let (mut a, mut b) = (0.0, 0.0);
    for (n, sample) in samples.iter().enumerate() {
        let turn = n as f32 / rate * pitch * std::f32::consts::TAU;
        a += sample * turn.sin();
        b += sample * turn.cos();
    }
    (a * a + b * b).sqrt() * 2.0 / samples.len() as f32
}

fn check_voices(file: &[u8], ms: std::ops::Range<u32>) {
    let sound = Sound::decode(file).unwrap();
    assert!(ms.contains(&sound.duration_ms()), "{}", sound.duration_ms());
    let (samples, rate) = (&sound.samples, sound.rate as f32);
    let middle = &samples[samples.len() / 3..samples.len() * 2 / 3];
    assert!((share(middle, rate, 440.0) - 0.3).abs() < 0.05);
    assert!((share(middle, rate, 1200.0) - 0.2).abs() < 0.05);
    assert!(share(middle, rate, 800.0) < 0.02);
}

#[test]
fn both_voices_are_on_it() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Cuộc gọi.m4a");
    let mut tape = Tape::start(&path, None).unwrap();
    for turn in 0..151 {
        assert!(tape.say(&tone(440.0, turn, 0.3), &tone(1200.0, turn, 0.2)));
    }
    assert_eq!(tape.duration_ms(), 3020);
    assert!(!path.exists(), "not before it is whole");
    assert_eq!(tape.finish().unwrap(), path);
    let file = std::fs::read(&path).unwrap();
    assert_eq!(&file[4..8], b"ftyp");
    assert!((6_000..20_000).contains(&file.len()), "{}", file.len());
    check_voices(&file, 3000..3150);
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[test]
fn pictures_and_voices_are_on_it_together() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("call.mp4");
    let pace = Pace {
        pictures_per_second: 25,
        bits_per_second: 600_000,
    };
    let mut coder = library().coder(320, 240, pace).unwrap();
    let first = coder.make(&picture(320, 240, 0), 0, true).unwrap().unwrap();
    let mut tape = Tape::start(&path, Some((&first, 320, 240))).unwrap();
    for turn in 0..150_u32 {
        assert!(tape.say(
            &tone(440.0, turn as usize, 0.3),
            &tone(1200.0, turn as usize, 0.2)
        ));
        // One for every other 20 ms.
        if turn % 2 == 0 && turn > 0 {
            let ms = i64::from(turn) * 20;
            if let Some(made) = coder
                .make(&picture(320, 240, turn), ms, turn == 100)
                .unwrap()
            {
                assert!(tape.show(&made, u64::from(turn) * 20));
            }
        }
    }
    tape.finish().unwrap();
    let file = std::fs::read(&path).unwrap();
    check_voices(&file, 2950..3150);
    let facts = FilmFacts::of(file.clone()).unwrap();
    assert_eq!((facts.first.width, facts.first.height), (320, 240));
    assert!(
        (2900..3150).contains(&facts.duration_ms),
        "{}",
        facts.duration_ms
    );
    let film = Film::open(file, Output::Nowhere).unwrap();
    film.play();
    // Whoever does not look for longer misses nothing, so more than this would not pass at once.
    std::thread::sleep(std::time::Duration::from_millis(240));
    let seen = film.take_picture().expect("a picture");
    assert!(seen.ms > 100, "{}", seen.ms);
}

#[test]
fn what_is_not_finished_leaves_nothing_behind() {
    let folder = tempfile::tempdir().unwrap();
    let mut tape = Tape::start(&folder.path().join("a.m4a"), None).unwrap();
    // Loud voices are no trouble.
    tape.say(&tone(300.0, 0, 1.0), &tone(300.0, 0, 1.0));
    drop(tape);
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    let nowhere = folder.path().join("no folder").join("a.m4a");
    assert_eq!(Tape::start(&nowhere, None).err(), Some(NotKept));
    // Shorter than what the encoder works with.
    let path = folder.path().join("short.m4a");
    let mut tape = Tape::start(&path, None).unwrap();
    tape.say(&[0.0; SPEECH_FRAME], &[0.0; SPEECH_FRAME]);
    assert!(tape.finish().is_ok());
}
