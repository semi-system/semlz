//! Names the cameras of this computer. With the word `look`, also opens the first one for two seconds and tells what
//! kind of pictures it gives. Nothing is kept.

use std::time::{Duration, Instant};

use im_codec::{Camera, Output, cameras};

fn main() {
    let list = cameras(Output::Loudspeaker);
    println!("{} cameras", list.len());
    for camera in &list {
        println!("  {}", camera.name);
    }
    if std::env::args().nth(1).as_deref() != Some("look") {
        return;
    }
    let Some(first) = list.first() else { return };
    let start = Instant::now();
    let Ok(mut camera) = Camera::open(Output::Loudspeaker, &first.id) else {
        println!("it cannot be opened");
        return;
    };
    println!("open after {:?}", start.elapsed());
    let (mut count, mut size) = (0, (0, 0));
    while start.elapsed() < Duration::from_secs(2) {
        match camera.take() {
            Ok(Some(taken)) => {
                count += 1;
                size = (taken.width, taken.height);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => {
                println!("it is gone");
                break;
            }
        }
    }
    println!("{count} pictures of {size:?}");
}
