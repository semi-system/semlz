//! Real cameras are only looked at by `examples/cameras.rs`, because a computer for tests has none.

use std::time::{Duration, Instant};

use im_codec::{Camera, NoCamera, Output, cameras, i420_size};

#[test]
fn a_camera_gives_one_picture_after_the_other() {
    let list = cameras(Output::Nowhere);
    let mut camera = Camera::open(Output::Nowhere, &list[0].id).unwrap();
    let start = Instant::now();
    let mut pictures = Vec::new();
    while start.elapsed() < Duration::from_millis(400) {
        pictures.extend(camera.take().unwrap());
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!((8..=13).contains(&pictures.len()), "{}", pictures.len());
    assert_eq!(pictures[0].i420.len(), i420_size(320, 240));
    assert_eq!(pictures[0].shown.pixels.len(), 320 * 240 * 4);
    assert_ne!(pictures[0], pictures[1]);
}

#[test]
fn without_a_camera_there_is_none() {
    assert!(cameras(Output::Deaf).is_empty());
    assert!(matches!(Camera::open(Output::Deaf, ""), Err(NoCamera)));
    // Asking the system does no harm, whatever it has.
    let _ = cameras(Output::Loudspeaker);
    assert!(Camera::open(Output::Loudspeaker, "no such camera \u{0} at all").is_err());
    assert!(Camera::open(Output::Loudspeaker, "no such camera").is_err());
}
