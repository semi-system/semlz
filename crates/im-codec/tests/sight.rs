//! `camera.h264` is a second of FFmpeg's test pattern, 320 by 240 with 15 pictures, in the form of Annex B.
//! Every picture begins with a delimiter, and the first and the ninth stand by themselves.

use std::time::Instant;

use im_codec::{Sight, Unreadable};

const CAMERA: &[u8] = include_bytes!("data/camera.h264");

fn pictures() -> Vec<&'static [u8]> {
    let begins = |at: &usize| CAMERA[*at..].starts_with(&[0, 0, 0, 1, 9]);
    let mut starts: Vec<_> = (0..CAMERA.len()).filter(begins).collect();
    starts.push(CAMERA.len());
    starts
        .windows(2)
        .map(|two| &CAMERA[two[0]..two[1]])
        .collect()
}

#[test]
fn every_picture_is_seen_as_soon_as_it_is_there() {
    let mut sight = Sight::open().unwrap();
    let pictures = pictures();
    assert_eq!(pictures.len(), 15);
    let start = Instant::now();
    let mut last = None;
    for picture in &pictures {
        let seen = sight.look(picture).unwrap().expect("without delay");
        assert_eq!((seen.width, seen.height), (320, 240));
        assert!(seen.pixels.chunks(4).all(|pixel| pixel[3] == 255));
        assert_ne!(last.as_ref(), Some(&seen), "it moves");
        last = Some(seen);
    }
    println!("{:?} for each", start.elapsed() / 15);
}

#[test]
fn it_goes_on_after_something_unreadable() {
    let mut sight = Sight::open().unwrap();
    assert_eq!(sight.look(&[]), Err(Unreadable));
    assert_eq!(sight.look(&[1, 2, 3, 4, 5]), Err(Unreadable));
    let pictures = pictures();
    // Nothing can be made of what builds upon others.
    assert!(!matches!(sight.look(pictures[3]), Ok(Some(_))));
    assert!(sight.look(pictures[0]).unwrap().is_some());
    let half = &pictures[1][..pictures[1].len() / 2];
    let _ = sight.look(half);
    assert!(sight.look(pictures[8]).unwrap().is_some());
    assert!(sight.look(pictures[9]).unwrap().is_some());
}

#[test]
fn no_bytes_of_a_stranger_do_any_harm() {
    let pictures = pictures();
    let mut state = 7_u32;
    let mut random = || {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (state >> 16) as usize
    };
    let mut sight = Sight::open().unwrap();
    for _ in 0..40 {
        for picture in &pictures {
            let mut picture = picture.to_vec();
            for _ in 0..1 + random() % 6 {
                let at = random() % picture.len();
                picture[at] = random() as u8;
            }
            let _ = sight.look(&picture);
        }
    }
    let _ = sight.look(pictures[0]);
    assert!(sight.look(pictures[8]).unwrap().is_some());
}
