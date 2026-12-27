use std::sync::atomic::AtomicBool;

use im_ocr::{OcrError, Reader, Word};

/// Three bubbles of a chat.
fn picture() -> (Vec<u8>, u32, u32) {
    let picture = image::load_from_memory(include_bytes!("chat.png")).unwrap();
    let picture = picture.into_luma8();
    let (width, height) = picture.dimensions();
    (picture.into_raw(), width, height)
}

fn lines(words: &[Word]) -> Vec<String> {
    let count = words.last().map_or(0, |word| word.line + 1);
    let line = |number| {
        let words = words.iter().filter(|word| word.line == number);
        let words: Vec<_> = words.map(|word| &*word.text).collect();
        words.join(" ")
    };
    (0..count).map(line).collect()
}

const SAID: [&str; 3] = [
    "Chiều nay họp lúc 9 giờ nhé",
    "Mã cửa là 1234, nhớ khóa lại",
    "Please bring the printed report",
];

#[test]
fn vietnamese_and_english_are_read_light_and_dark() {
    let mut reader = Reader::load().unwrap();
    let (grey, width, height) = picture();
    let go = AtomicBool::new(false);
    let light = reader.read(&grey, width, height, &go).unwrap();
    assert_eq!(lines(&light), SAID);
    let dark: Vec<_> = grey.iter().map(|point| 255 - point).collect();
    let dark = reader.read(&dark, width, height, &go).unwrap();
    assert_eq!(lines(&dark), SAID);
    for pair in light.windows(2) {
        let [a, b] = pair else { unreachable!() };
        if a.line == b.line {
            assert!(a.x + a.width <= b.x + 0.01, "{a:?} {b:?}");
        } else {
            assert!(a.y + a.height < b.y, "{a:?} {b:?}");
        }
        assert!(a.width > 0.0 && a.x + a.width <= 1.0);
    }
}

#[test]
fn a_tall_picture_is_read_in_order() {
    let (grey, width, height) = picture();
    // The same chat over and over, as in a long screenshot.
    let tall = grey.repeat(12);
    let mut reader = Reader::load().unwrap();
    let go = AtomicBool::new(false);
    for _ in 0..2 {
        let words = reader.read(&tall, width, height * 12, &go).unwrap();
        let said: Vec<_> = SAID.iter().cycle().take(36).copied().collect();
        assert_eq!(lines(&words), said);
        let last = words.last().unwrap();
        assert!(last.y > 0.95 && last.y + last.height <= 1.0, "{last:?}");
        assert!(words.windows(2).all(|pair| pair[0].y <= pair[1].y + 0.01));
    }
    let stop = AtomicBool::new(true);
    let stopped = reader.read(&tall, width, height * 12, &stop);
    assert_eq!(stopped, Err(OcrError::Stopped));
}

#[test]
fn what_cannot_be_read_does_no_harm() {
    let mut reader = Reader::load().unwrap();
    let (go, stop) = (AtomicBool::new(false), AtomicBool::new(true));
    let (grey, width, height) = picture();
    assert_eq!(
        reader.read(&grey, width, height, &stop),
        Err(OcrError::Stopped)
    );
    for (points, width, height) in [(0, 0, 0), (10, 3, 3), (40_000, 40_000, 1), (5, 0, 5)] {
        let read = reader.read(&vec![255; points], width, height, &go);
        assert_eq!(read, Err(OcrError::Failed), "{width} x {height}");
    }
    for (width, height) in [(1, 1), (3, 900), (900, 2), (64, 64)] {
        let empty = vec![255; (width * height) as usize];
        assert_eq!(reader.read(&empty, width, height, &go), Ok(vec![]));
    }
    // It still works after all that.
    assert_eq!(
        lines(&reader.read(&grey, width, height, &go).unwrap()).len(),
        3
    );
}
