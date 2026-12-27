//! Reads a picture and shows its lines, to try the library on some system.
//!
//! Usage: read PICTURE, beside the folder `ocr`

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use im_ocr::Reader;

fn main() {
    let path = std::env::args().nth(1).expect("a picture");
    let picture = image::open(path).expect("a picture that can be read");
    let picture = picture.into_luma8();
    let (width, height) = picture.dimensions();
    let begun = Instant::now();
    let mut reader = Reader::load().expect("the folder `ocr` beside the program");
    let loaded = begun.elapsed();
    let words = reader.read(&picture, width, height, &AtomicBool::new(false));
    let read = begun.elapsed() - loaded;
    let mut line = 0;
    for word in words.expect("it can be read") {
        if word.line != line {
            line = word.line;
            println!();
        }
        print!("{} ", word.text);
    }
    println!("\nloaded in {loaded:?}, read in {read:?}");
}
