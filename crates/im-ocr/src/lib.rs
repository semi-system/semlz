//! Reads the text in pictures. The library for it is made by `tools/build_ocr.sh`, and is only loaded when
//! somebody looks at a picture.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use libloading::Library;

/// Of include/ocr.h.
const INTERFACE: c_int = 2;
const NAME: &str = "ocr";
/// What it knows about a language, which here is Vietnamese. That reads English almost as well: 98 of 100 words.
const KNOWLEDGE: &str = "vie.traineddata";
const LANGUAGE: &CStr = c"vie";
/// Of screenshots of chats, 3 right words of 1600 were below this. At 50 it would be 21.
const SURE_ENOUGH: i32 = 30;
/// Signs that stand alone between words. Others are drawings that were taken for letters.
/// How many rows of points are read at a time. Reading a page as a whole takes 67 MB, and like this 26 MB.
const STRIP: usize = 400;
/// Rows whose points differ by less than this are empty.
const EVEN: u8 = 24;
const SIGNS: &str = "-–—&+/=…:•|";

/// Something that was read. Places are parts of the width and the height of the picture, from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// Counted from 0, in the order in which one reads.
    pub line: u32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OcrError {
    /// The library is missing or is another one than it should be, or there was no memory.
    Unavailable,
    /// The picture cannot be read, for example because it is too large.
    Failed,
    Stopped,
}

#[repr(C)]
struct RawWord {
    text: *const c_char,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    line: i32,
    confidence: i32,
}

type Stop = unsafe extern "C" fn(*mut c_void) -> c_int;

struct Functions {
    new: unsafe extern "C" fn(*const u8, usize, *const c_char) -> *mut c_void,
    read: unsafe extern "C" fn(
        *mut c_void,
        *const u8,
        i32,
        i32,
        Stop,
        *mut c_void,
        *mut *const RawWord,
        *mut usize,
    ) -> c_int,
    free: unsafe extern "C" fn(*mut c_void),
    give_way: unsafe extern "C" fn(),
    /// Whatever was found in it is only good for as long as it is here.
    _library: Library,
}

/// Uses one thread, and as little memory as possible: see docs/plans/2026-12-27-m6-text-in-pictures.md.
pub struct Reader {
    functions: Functions,
    raw: NonNull<c_void>,
}

// SAFETY: it is plain memory that belongs to nobody else, and every use takes `&mut self`.
unsafe impl Send for Reader {}

impl Reader {
    /// Takes a moment.
    pub fn load() -> Result<Self, OcrError> {
        let folder = folder().ok_or_else(|| {
            log::error!("{NAME} is missing");
            OcrError::Unavailable
        })?;
        let file = libloading::library_filename(NAME);
        // In a bundle for macOS, libraries and data are not together.
        let places = [
            folder.join(&file),
            folder.join("../../Frameworks").join(&file),
        ];
        let place = places.iter().find(|place| place.is_file());
        let place = place.ok_or_else(|| {
            log::error!("the library {NAME} is missing");
            OcrError::Unavailable
        })?;
        // SAFETY: it does nothing when it is loaded.
        let library = unsafe { Library::new(place) };
        let library = library.map_err(|error| {
            log::error!("{NAME} cannot be loaded: {error}");
            OcrError::Unavailable
        })?;
        // SAFETY: the types are those of the header of this version, which our own build has made.
        let functions = unsafe {
            let interface: unsafe extern "C" fn() -> c_int = find(&library, "ocr_interface")?;
            if interface() != INTERFACE {
                log::error!("{NAME} is of another version");
                return Err(OcrError::Unavailable);
            }
            Functions {
                new: find(&library, "ocr_new")?,
                read: find(&library, "ocr_read")?,
                free: find(&library, "ocr_free")?,
                give_way: find(&library, "ocr_give_way")?,
                _library: library,
            }
        };
        let knowledge = std::fs::read(folder.join(KNOWLEDGE)).map_err(|error| {
            log::error!("{KNOWLEDGE} cannot be read: {error}");
            OcrError::Unavailable
        })?;
        // SAFETY: it copies what it is given.
        let raw =
            unsafe { (functions.new)(knowledge.as_ptr(), knowledge.len(), LANGUAGE.as_ptr()) };
        let raw = NonNull::new(raw).ok_or(OcrError::Unavailable)?;
        Ok(Self { functions, raw })
    }

    /// From now on this thread lets all others go first. It should not be used for anything else afterwards.
    pub fn give_way(&self) {
        // SAFETY: it takes nothing.
        unsafe { (self.functions.give_way)() }
    }

    /// `grey` has one byte for each point, in rows from top to bottom. Gives up soon after `stop` was set.
    pub fn read(
        &mut self,
        grey: &[u8],
        width: u32,
        height: u32,
        stop: &AtomicBool,
    ) -> Result<Vec<Word>, OcrError> {
        let points = u64::from(width) * u64::from(height);
        if points == 0 || points != grey.len() as u64 {
            return Err(OcrError::Failed);
        }
        let page = Page {
            grey,
            width: width as usize,
            height: height as usize,
        };
        let strips = page.strips();
        let words: Result<Vec<_>, _> = strips
            .iter()
            .map(|rows| self.read_strip(&page, rows, stop))
            .collect();
        Ok(tidied(words?))
    }

    /// Reads `rows` of the picture. Places are parts of the whole one.
    fn read_strip(
        &mut self,
        page: &Page<'_>,
        rows: &Range<usize>,
        stop: &AtomicBool,
    ) -> Result<Vec<Word>, OcrError> {
        let (mut words, mut count) = (null(), 0);
        let grey = &page.grey[rows.start * page.width..rows.end * page.width];
        let (Ok(across), Ok(down)) = (i32::try_from(page.width), i32::try_from(rows.len())) else {
            return Err(OcrError::Failed);
        };
        // SAFETY: `grey` is as large as is said here, and `stop` and the places for the answer outlive the call.
        let result = unsafe {
            (self.functions.read)(
                self.raw.as_ptr(),
                grey.as_ptr(),
                across,
                down,
                is_set,
                std::ptr::from_ref(stop).cast_mut().cast(),
                &raw mut words,
                &raw mut count,
            )
        };
        match result {
            0 if count == 0 => return Ok(Vec::new()),
            0 => {}
            1 => return Err(OcrError::Stopped),
            _ => return Err(OcrError::Failed),
        }
        // SAFETY: there are so many, and they are good until this is used again.
        let words = unsafe { std::slice::from_raw_parts(words, count) };
        let found = words.iter().filter_map(|word| {
            // SAFETY: every word has a text that ends with a zero.
            let text = unsafe { CStr::from_ptr(word.text) }.to_str().ok()?.trim();
            let sure = word.confidence >= SURE_ENOUGH && is_text(text);
            let part = |length: f32, whole: usize| (length / whole as f32).clamp(0.0, 1.0);
            sure.then(|| Word {
                text: text.into(),
                line: u32::try_from(word.line).unwrap_or(0),
                x: part(word.x as f32, page.width),
                y: part(rows.start as f32 + word.y as f32, page.height),
                width: part(word.width as f32, page.width),
                height: part(word.height as f32, page.height),
            })
        });
        Ok(found.collect())
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: it was created by the function that belongs to this one, and is not used again.
        unsafe { (self.functions.free)(self.raw.as_ptr()) }
    }
}

struct Page<'a> {
    grey: &'a [u8],
    width: usize,
    height: usize,
}

impl Page<'_> {
    /// A tall picture in pieces, each up to an empty row, because that takes less memory. A wide one may have
    /// columns, whose lines would get mixed up.
    fn strips(&self) -> Vec<Range<usize>> {
        let is_empty = |row: usize| {
            let row = &self.grey[row * self.width..(row + 1) * self.width];
            let (least, most) = row.iter().fold((u8::MAX, 0), |(least, most), point| {
                (least.min(*point), most.max(*point))
            });
            most - least < EVEN
        };
        let mut strips = Vec::new();
        let mut start = 0;
        while start < self.height {
            let far = start + STRIP;
            // A small rest is no strip of its own.
            let end = if self.height <= self.width || far + STRIP / 2 >= self.height {
                self.height
            } else {
                let before = (start + STRIP / 3..far).rev().find(|row| is_empty(*row));
                let after = || (far..self.height).find(|row| is_empty(*row));
                before.or_else(after).unwrap_or(self.height)
            };
            strips.push(start..end);
            start = end;
        }
        strips
    }
}

fn is_text(word: &str) -> bool {
    word.chars().any(char::is_alphanumeric)
        || (!word.is_empty() && word.chars().all(|sign| SIGNS.contains(sign)))
}

/// Without lines that have neither letters nor digits, which are drawings. The others are counted anew.
fn tidied(strips: Vec<Vec<Word>>) -> Vec<Word> {
    let mut lines: Vec<Vec<Word>> = Vec::new();
    for words in strips {
        let mut last = None;
        for word in words {
            if last != Some(word.line) {
                last = Some(word.line);
                lines.push(Vec::new());
            }
            lines.last_mut().expect("one was just put there").push(word);
        }
    }
    let says = |line: &Vec<Word>| {
        line.iter()
            .any(|word| word.text.chars().any(char::is_alphanumeric))
    };
    let lines = lines.into_iter().filter(says).zip(0..);
    lines
        .flat_map(|(line, number)| {
            line.into_iter().map(move |word| Word {
                line: number,
                ..word
            })
        })
        .collect()
}

unsafe extern "C" fn is_set(stop: *mut c_void) -> c_int {
    // SAFETY: it is what `read` was given.
    let stop = unsafe { &*stop.cast::<AtomicBool>() };
    c_int::from(stop.load(Relaxed))
}

/// Only where our own is, never wherever the system would look.
fn folder() -> Option<PathBuf> {
    let program = std::env::current_exe().unwrap_or_default();
    let beside = program.parent().unwrap_or(Path::new(""));
    let mut places = vec![
        beside.join(NAME),
        // In a bundle for macOS.
        beside.join("../Resources").join(NAME),
    ];
    places.extend(built().map(|place| place.join(NAME)));
    let is_there = |place: &PathBuf| place.join(KNOWLEDGE).is_file();
    places.into_iter().find(is_there)
}

/// Where the build has it, for tests.
#[cfg(debug_assertions)]
fn built() -> Option<PathBuf> {
    Some(env!("IM_OCR_DIR").into())
}

#[cfg(not(debug_assertions))]
fn built() -> Option<PathBuf> {
    None
}

/// # Safety
/// `T` has to be the type that the function has in its header.
unsafe fn find<T: Copy>(library: &Library, name: &str) -> Result<T, OcrError> {
    // SAFETY: as the caller promises.
    let found = unsafe { library.get::<T>(name.as_bytes()) };
    found.map(|function| *function).map_err(|_| {
        log::error!("{name} is missing in its library");
        OcrError::Unavailable
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_are_no_lines() {
        let word = |text: &str, line| Word {
            text: text.into(),
            line,
            x: 0.0,
            y: 0.0,
            width: 0.1,
            height: 0.1,
        };
        let words = vec![
            word("–", 0),
            word("một", 1),
            word("–", 1),
            word("…", 2),
            word("hai", 4),
        ];
        let kept = tidied(vec![words]);
        let kept: Vec<_> = kept.iter().map(|word| (&*word.text, word.line)).collect();
        assert_eq!(kept, [("một", 0), ("–", 0), ("hai", 1)]);
        assert!(is_text("b2") && is_text("–") && !is_text("®%") && !is_text(""));
    }

    #[test]
    fn a_tall_page_is_cut_where_nothing_is_written() {
        // Lines of 30 rows every 60, and once a drawing of 700.
        let (width, height) = (50, 3000);
        let is_dark = |row: usize| (900..1600).contains(&row) || row % 60 < 30;
        let mut grey = vec![255; width * height];
        for row in (0..height).filter(|row| is_dark(*row)) {
            grey[row * width + 20] = 0;
        }
        let page = |width, height| Page {
            grey: &grey,
            width,
            height,
        };
        let strips = page(width, height).strips();
        assert!(strips.len() > 4, "{strips:?}");
        assert_eq!((strips[0].start, strips.last().unwrap().end), (0, height));
        for pair in strips.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
            assert!(!is_dark(pair[1].start), "{strips:?}");
        }
        // What has columns, or is small, stays whole.
        assert_eq!(page(height, width).strips().len(), 1);
        assert_eq!(page(width, 550).strips().len(), 1);
    }
}
