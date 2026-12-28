//! Cisco's file, and pictures to try it with.

use std::path::PathBuf;

use im_codec::{OpenH264, i420_size};

pub fn library() -> OpenH264 {
    let system = format!("{}_{}", std::env::consts::ARCH, std::env::consts::OS);
    let name = format!("OPENH264_{}", system.to_uppercase());
    let file = std::env::var_os(&name).unwrap_or_else(|| {
        panic!("{name} is not set: eval \"$(python3 tools/fetch_openh264.py)\"")
    });
    OpenH264::load(&PathBuf::from(file)).unwrap()
}

/// A slope that wanders, with some noise, as a camera has it.
pub fn picture(width: u32, height: u32, turn: u32) -> Vec<u8> {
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
