//! Opens the devices of this computer as a call does, for three seconds and without a sound, and tells what
//! comes of it.
//!
//! Usage: devices, beside the folders `opus` and `webrtc`

use std::time::{Duration, Instant};

use im_codec::{Output, Speech, Talk};

fn main() {
    let speech = Speech::load().expect("opus and webrtc beside the program");
    let begun = Instant::now();
    let Ok(mut talk) = Talk::start(Output::Loudspeaker, &speech) else {
        println!("neither a microphone nor a loudspeaker");
        return;
    };
    println!("open after {:?}", begun.elapsed());
    let (mut frames, mut level) = (0, 0);
    while begun.elapsed() < Duration::from_secs(3) {
        if let Some(search) = talk.search() {
            talk.take_over(search());
        }
        while talk.take().is_some() {
            frames += 1;
        }
        level = talk.level().max(level);
        std::thread::sleep(Duration::from_millis(20));
    }
    let missing = talk.search().is_some();
    println!(
        "a microphone: {}, something missing: {missing}, {frames} pieces of 20 ms, loudest {level}",
        talk.has_microphone()
    );
}
