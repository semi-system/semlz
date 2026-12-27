//! `tone.*` are one second of 440 Hz and one of silence, made for these tests.

use im_codec::{NotASound, Sound};

const BARE: &[u8] = include_bytes!("data/tone.aac");
const TWO_CHANNELS: &[u8] = include_bytes!("data/stereo.aac");
const IN_A_FILE: &[u8] = include_bytes!("data/tone.m4a");

#[test]
fn both_forms_of_voice_messages_are_heard() {
    for bytes in [BARE, IN_A_FILE] {
        let sound = Sound::decode(bytes).unwrap();
        assert_eq!(sound.rate, 16_000);
        let ms = sound.duration_ms();
        assert!((1950..=2200).contains(&ms), "{ms} ms");
        // A wave crosses zero twice.
        let part = &sound.samples[4_000..12_000];
        let crossings = part.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0));
        let crossings = crossings.count();
        assert!(
            (430..=450).contains(&crossings),
            "{crossings} in half a second"
        );
    }
}

#[test]
fn loud_and_quiet_parts_are_told_apart() {
    let peaks = Sound::decode(BARE).unwrap().peaks(20);
    assert_eq!(peaks.len(), 20);
    assert!(peaks[2..8].iter().all(|p| *p > 200), "{peaks:?}");
    assert!(peaks[14..].iter().all(|p| *p < 20), "{peaks:?}");
}

#[test]
fn what_is_no_sound_is_refused_and_damage_survived() {
    assert_eq!(Sound::decode(&[]), Err(NotASound));
    assert_eq!(
        Sound::decode(&b"<html>not here</html>".repeat(50)),
        Err(NotASound)
    );
    let mut damaged = BARE.to_vec();
    let middle = damaged.len() / 2;
    damaged[middle..middle + 40].fill(0xff);
    let _ = Sound::decode(&damaged);
    for length in [10, 100, 1000] {
        let _ = Sound::decode(&BARE[..length]);
    }
}

#[test]
fn other_channels_in_the_middle_end_it() {
    let alone = Sound::decode(BARE).unwrap().duration_ms();
    let both = Sound::decode(&[TWO_CHANNELS, BARE].concat()).unwrap();
    assert!(both.duration_ms() < alone, "only the first part");
    assert!(Sound::decode(&[BARE, TWO_CHANNELS, BARE].concat()).is_ok());
}
