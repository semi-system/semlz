//! With the file that Cisco has built. `tools/fetch_openh264.py` tells where it is.

use std::path::PathBuf;
use std::time::Instant;

use im_codec::{NotCoded, OpenH264, Pace, PictureCoder, Sight, i420_size};

const PACE: Pace = Pace {
    pictures_per_second: 30,
    bits_per_second: 600_000,
};

fn library() -> OpenH264 {
    let system = format!("{}_{}", std::env::consts::ARCH, std::env::consts::OS);
    let name = format!("OPENH264_{}", system.to_uppercase());
    let file = std::env::var_os(&name).unwrap_or_else(|| {
        panic!("{name} is not set: eval \"$(python3 tools/fetch_openh264.py)\"")
    });
    OpenH264::load(&PathBuf::from(file)).unwrap()
}

/// A slope that wanders, with some noise, as a camera has it.
fn picture(width: u32, height: u32, turn: u32) -> Vec<u8> {
    let mut picture = vec![128; i420_size(width, height)];
    let mut noise = turn.wrapping_mul(7919) + 1;
    for y in 0..height {
        for x in 0..width {
            noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let slope = (x + 4 * turn) % 256 / 2 + y * 100 / height;
            picture[(y * width + x) as usize] = (slope + (noise >> 16) % 6) as u8;
        }
    }
    picture
}

fn coder(library: &OpenH264) -> PictureCoder {
    library.coder(640, 480, PACE).unwrap()
}

#[test]
fn what_is_made_can_be_seen_at_the_other_end_at_once() {
    let library = library();
    let mut coder = coder(&library);
    let mut sight = Sight::open().unwrap();
    let (mut bytes, mut seen, mut time) = (0, 0, 0.0);
    for turn in 0..90 {
        let original = picture(640, 480, turn);
        let start = Instant::now();
        let made = coder.make(&original, i64::from(turn) * 33, false).unwrap();
        time += start.elapsed().as_secs_f64();
        let Some(made) = made else { continue };
        assert_eq!(made.is_whole, turn == 0, "only the first");
        assert!(made.bytes.starts_with(&[0, 0, 0, 1]));
        bytes += made.bytes.len();
        let shown = sight.look(&made.bytes).unwrap().expect("without delay");
        assert_eq!((shown.width, shown.height), (640, 480));
        seen += 1;
        // Grey stays grey, and about as bright as it was.
        let place = 240 * 640 + 320;
        let grey = shown.pixels[place * 4];
        let wanted = (f32::from(original[place]) - 16.0) * 255.0 / 219.0;
        assert!(
            (f32::from(grey) - wanted).abs() < 30.0,
            "{grey} for {wanted}"
        );
    }
    println!(
        "{seen} of 90, {} kbit/s, {:.2} ms each",
        bytes * 8 / 3000,
        time / 90.0 * 1000.0
    );
    assert!(seen > 80, "{seen}");
    assert!((200_000..900_000).contains(&(bytes * 8 / 3)), "{bytes}");
}

#[test]
fn a_whole_picture_comes_when_it_is_asked_for() {
    let library = library();
    let mut coder = coder(&library);
    let mut late = Sight::open().unwrap();
    let mut wholes = Vec::new();
    for turn in 0..30 {
        let made = coder.make(&picture(640, 480, turn), i64::from(turn) * 33, turn == 20);
        if let Some(made) = made.unwrap() {
            if made.is_whole {
                wholes.push(turn);
            }
            if turn >= 20 {
                assert!(late.look(&made.bytes).unwrap().is_some());
            }
        }
    }
    assert_eq!(wholes, [0, 20]);
}

#[test]
fn a_lower_limit_makes_less_of_it() {
    let library = library();
    let mut coder = coder(&library);
    let size = |turns: std::ops::Range<u32>, coder: &mut PictureCoder| -> usize {
        turns
            .filter_map(|turn| {
                coder
                    .make(&picture(640, 480, turn), i64::from(turn) * 33, false)
                    .unwrap()
            })
            .map(|made| made.bytes.len())
            .sum()
    };
    size(0..30, &mut coder);
    let before = size(30..90, &mut coder);
    coder.limit(150_000);
    size(90..120, &mut coder);
    let after = size(120..180, &mut coder);
    assert!(after * 2 < before, "{after} after {before}");
}

#[test]
fn nonsense_is_refused() {
    let library = library();
    for (width, height) in [(641, 480), (640, 0), (4000, 480), (8, 8)] {
        assert!(library.coder(width, height, PACE).is_err());
    }
    assert_eq!(coder(&library).make(&[0; 100], 0, false), Err(NotCoded));
    assert!(OpenH264::load(&PathBuf::from("no such file")).is_err());
    let other = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    assert!(OpenH264::load(&PathBuf::from(other)).is_err());
}
