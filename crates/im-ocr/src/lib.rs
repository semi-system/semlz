//! Reads the text in pictures. The library for it is made by `tools/build_ocr.sh`, and is only loaded when
//! somebody looks at a picture.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use libloading::Library;

/// Of include/ocr.h.
const INTERFACE: c_int = 1;
const NAME: &str = "ocr";
/// What it knows about a language, which here is Vietnamese. That reads English almost as well: 98 of 100 words.
const KNOWLEDGE: &str = "vie.traineddata";
const LANGUAGE: &CStr = c"vie";
/// Of screenshots of chats, 3 right words of 1600 were below this. At 50 it would be 21.
const SURE_ENOUGH: i32 = 30;
/// Signs that stand alone between words. Others are drawings that were taken for letters.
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
    /// Whatever was found in it is only good for as long as it is here.
    _library: Library,
}

/// Takes about 15 MB for as long as it is there.
pub struct Reader {
    functions: Functions,
    state: NonNull<c_void>,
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
        let knowledge = std::fs::read(folder.join(KNOWLEDGE)).map_err(|error| {
            log::error!("{KNOWLEDGE} cannot be read: {error}");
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
        let (functions, state) = unsafe {
            let interface: unsafe extern "C" fn() -> c_int = find(&library, "ocr_interface")?;
            if interface() != INTERFACE {
                log::error!("{NAME} is of another version");
                return Err(OcrError::Unavailable);
            }
            let new: unsafe extern "C" fn(*const u8, usize, *const c_char) -> *mut c_void =
                find(&library, "ocr_new")?;
            let functions = Functions {
                read: find(&library, "ocr_read")?,
                free: find(&library, "ocr_free")?,
                _library: library,
            };
            let state = new(knowledge.as_ptr(), knowledge.len(), LANGUAGE.as_ptr());
            (functions, state)
        };
        let state = NonNull::new(state).ok_or(OcrError::Unavailable)?;
        Ok(Self { functions, state })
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
        let (Ok(across), Ok(down)) = (i32::try_from(width), i32::try_from(height)) else {
            return Err(OcrError::Failed);
        };
        if points == 0 || points != grey.len() as u64 {
            return Err(OcrError::Failed);
        }
        let (mut words, mut count) = (null(), 0);
        // SAFETY: `grey` is as large as was checked, and `stop` and the places for the answer outlive the call.
        let result = unsafe {
            (self.functions.read)(
                self.state.as_ptr(),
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
        // SAFETY: there are so many, and they are good until the reader is used again.
        let words = unsafe { std::slice::from_raw_parts(words, count) };
        let found = words.iter().filter_map(|word| {
            // SAFETY: every word has a text that ends with a zero.
            let text = unsafe { CStr::from_ptr(word.text) }.to_str().ok()?.trim();
            let sure = word.confidence >= SURE_ENOUGH && is_text(text);
            let part = |length: i32, whole: u32| (length as f32 / whole as f32).clamp(0.0, 1.0);
            sure.then(|| Word {
                text: text.into(),
                line: u32::try_from(word.line).unwrap_or(0),
                x: part(word.x, width),
                y: part(word.y, height),
                width: part(word.width, width),
                height: part(word.height, height),
            })
        });
        Ok(tidied(found.collect()))
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: it was created by the function that belongs to this one, and is not used again.
        unsafe { (self.functions.free)(self.state.as_ptr()) }
    }
}

fn is_text(word: &str) -> bool {
    word.chars().any(char::is_alphanumeric)
        || (!word.is_empty() && word.chars().all(|sign| SIGNS.contains(sign)))
}

/// Without lines that have neither letters nor digits, which are drawings. The others are counted anew.
fn tidied(words: Vec<Word>) -> Vec<Word> {
    let mut lines: Vec<Vec<Word>> = Vec::new();
    let mut last = None;
    for word in words {
        if last != Some(word.line) {
            last = Some(word.line);
            lines.push(Vec::new());
        }
        lines.last_mut().expect("one was just put there").push(word);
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
        let kept = tidied(words);
        let kept: Vec<_> = kept.iter().map(|word| (&*word.text, word.line)).collect();
        assert_eq!(kept, [("một", 0), ("–", 0), ("hai", 1)]);
        assert!(is_text("b2") && is_text("–") && !is_text("®%") && !is_text(""));
    }
}
