//! Names the cameras, microphones and loudspeakers of this computer. With the word `screen`
//! and its width and height, looks at the first screen instead of the first camera. With the word `look`, also opens the first camera for two seconds and tells what
//! kind of pictures it gives. Nothing is kept.

use std::time::{Duration, Instant};

use im_codec::{Camera, DeviceKind, Output, ScreenPlace, View, devices};

fn main() {
    for kind in [DeviceKind::Microphone, DeviceKind::Loudspeaker] {
        println!("{kind:?}");
        for device in devices(Output::Loudspeaker, kind) {
            println!("  {}", device.name);
        }
    }
    let list = devices(Output::Loudspeaker, DeviceKind::Camera);
    println!("{} cameras", list.len());
    for camera in &list {
        println!("  {}", camera.name);
    }
    let words: Vec<String> = std::env::args().skip(1).collect();
    let start = Instant::now();
    let opened = match words.first().map(String::as_str) {
        Some("look") => Camera::open_view(Output::Loudspeaker, View::Camera),
        Some("screen") => {
            let side = |n: usize| words.get(n).and_then(|side| side.parse().ok()).unwrap_or(0);
            let place = ScreenPlace {
                index: 0,
                x: 0,
                y: 0,
                width: side(1),
                height: side(2),
            };
            Camera::open_view(Output::Loudspeaker, View::Screen(place))
        }
        _ => return,
    };
    let Ok(mut camera) = opened else {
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
