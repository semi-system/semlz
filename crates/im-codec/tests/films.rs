//! `film.mp4` is two seconds of FFmpeg's test pattern with a tone, `turned.mp4` a part of it that
//! says it was filmed sideways. `moving.gif` has five pictures.

use std::thread::sleep;
use std::time::{Duration, Instant};

use im_codec::{Film, FilmFacts, FilmPicture, Output};

const FILM: &[u8] = include_bytes!("data/film.mp4");
const MOVING: &[u8] = include_bytes!("data/moving.gif");
const TURNED: &[u8] = include_bytes!("data/turned.mp4");

fn open(bytes: &[u8]) -> Film {
    Film::open(bytes.to_vec(), Output::Nowhere).unwrap()
}

fn next(film: &Film) -> FilmPicture {
    let start = Instant::now();
    loop {
        if let Some(picture) = film.take_picture() {
            return picture;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "no picture");
        sleep(Duration::from_millis(1));
    }
}

#[test]
fn it_opens_at_its_first_picture_and_waits() {
    let film = open(FILM);
    let first = next(&film);
    assert_eq!((first.ms, first.width, first.height), (0, 160, 90));
    assert_eq!(first.pixels.len(), 160 * 90 * 4);
    assert!(first.pixels.chunks(4).all(|p| p[3] == 255), "opaque");
    // The pattern has all of the pure colours.
    let near = |wanted: [u8; 3]| {
        let is_near = |p: &[u8]| p.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) < 60);
        first.pixels.chunks(4).any(|p| is_near(&p[..3]))
    };
    assert!(near([255, 0, 0]) && near([0, 255, 0]) && near([0, 0, 255]));
    sleep(Duration::from_millis(100));
    assert_eq!(film.take_picture(), None);
    let state = film.state();
    assert!(!state.playing && state.position_ms == 0, "{state:?}");
    assert!((1_990..=2_100).contains(&state.duration_ms), "{state:?}");
}

#[test]
fn pictures_come_when_it_is_their_time_until_the_end() {
    let film = open(FILM);
    film.play();
    let start = Instant::now();
    let mut seen = Vec::new();
    while film.state().playing {
        if let Some(picture) = film.take_picture() {
            let late = start.elapsed().as_millis() as i64 - picture.ms;
            assert!((-20..400).contains(&late), "{late} ms late");
            seen.push(picture.ms);
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        sleep(Duration::from_millis(4));
    }
    assert!(start.elapsed() > Duration::from_millis(1_900));
    assert!(seen.len() > 30, "{} pictures", seen.len());
    assert!(
        seen.is_sorted() && *seen.last().unwrap() >= 1_900,
        "{seen:?}"
    );
    // Once more from the beginning.
    film.play();
    assert!(next(&film).ms < 100);
}

#[test]
fn it_goes_by_as_fast_as_somebody_wants() {
    let film = open(FILM);
    film.set_speed(2.0);
    film.set_silent(true);
    film.play();
    let start = Instant::now();
    let mut last = 0;
    while film.state().playing {
        last = film.take_picture().map_or(last, |picture| picture.ms);
        assert!(start.elapsed() < Duration::from_secs(5));
        sleep(Duration::from_millis(4));
    }
    let took = start.elapsed().as_millis();
    assert!((900..1_800).contains(&took), "{took} ms for two seconds");
    assert!(last >= 1_900, "{last}");
    // Slower, and from another place on.
    film.set_speed(0.5);
    film.seek(1_500);
    let start = Instant::now();
    film.play();
    while film.state().playing {
        while film.take_picture().is_some() {}
        sleep(Duration::from_millis(4));
    }
    let took = start.elapsed().as_millis();
    assert!((900..2_000).contains(&took), "{took} ms for half a second");
}

#[test]
fn it_can_be_halted_and_moved_to_any_picture() {
    let film = open(FILM);
    for ms in [1_500, 300, 1_960, 0] {
        film.seek(ms);
        let picture = next(&film);
        assert!(
            (i64::from(ms) - 45..=i64::from(ms) + 5).contains(&picture.ms),
            "{} instead of {ms}",
            picture.ms
        );
        assert_eq!(film.state().position_ms, ms);
    }
    film.play();
    sleep(Duration::from_millis(100));
    film.pause();
    let halted = film.state();
    assert!(!halted.playing && halted.position_ms >= 60, "{halted:?}");
    sleep(Duration::from_millis(60));
    assert_eq!(film.state(), halted);
    film.seek(99_999);
    assert!(film.state().position_ms <= halted.duration_ms);
}

#[test]
fn a_film_from_a_turned_phone_says_so() {
    let film = open(TURNED);
    let state = film.state();
    assert_eq!((state.width, state.height), (90, 160));
    assert!(state.turns == 1 || state.turns == 3, "{state:?}");
    film.play();
    next(&film);
}

#[test]
fn what_is_no_film_is_refused_and_damage_survived() {
    let refused = |bytes: &[u8]| Film::open(bytes.to_vec(), Output::Nowhere).is_err();
    assert!(refused(&[]));
    assert!(refused(b"<html>not here</html>"));
    assert!(refused(include_bytes!("data/tone.m4a")), "only sound");
    for at in [2_000, 6_000, 12_000] {
        let mut damaged = FILM.to_vec();
        damaged[at..at + 200].fill(0x5a);
        if let Ok(film) = Film::open(damaged, Output::Nowhere) {
            film.play();
            sleep(Duration::from_millis(50));
            film.take_picture();
        }
    }
}

#[test]
fn moving_pictures_are_films_without_sound() {
    let film = open(MOVING);
    film.play();
    let mut seen = 0;
    while film.state().playing {
        seen += usize::from(film.take_picture().is_some());
        sleep(Duration::from_millis(5));
    }
    assert!((4..=5).contains(&seen), "{seen} pictures");
}

#[test]
fn a_film_is_known_without_watching_it() {
    let facts = FilmFacts::of(FILM.to_vec()).unwrap();
    assert_eq!((facts.first.width, facts.first.height), (160, 90));
    assert!((1_990..=2_100).contains(&facts.duration_ms));
    assert_eq!(facts.first, next(&open(FILM)));

    let facts = FilmFacts::of(TURNED.to_vec()).unwrap();
    let state = open(TURNED).state();
    assert_eq!(state.turns % 2, 1, "it was filmed sideways");
    let stored = next(&open(TURNED));
    assert_eq!(
        (facts.first.width, facts.first.height),
        (stored.height, stored.width)
    );
    // A quarter clockwise brings what was at the lower left to the upper left.
    let (width, height) = (stored.width as usize, stored.height as usize);
    if state.turns == 1 {
        let lower_left = (height - 1) * width * 4;
        assert_eq!(
            facts.first.pixels[..4],
            stored.pixels[lower_left..lower_left + 4]
        );
    }
    for other in [&b"no film"[..], include_bytes!("data/tone.m4a")] {
        assert!(FilmFacts::of(other.to_vec()).is_err());
    }
}
