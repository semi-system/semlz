//! Keeps a call in a file that common players can play: what both sides say and, if there is any, a picture.

use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::{CodedPicture, SPEECH_FRAME, SPEECH_RATE, SpeechFrame};

#[repr(C)]
struct RawTape {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn im_tape_open(
        write: unsafe extern "C" fn(*mut c_void, *const u8, i32) -> i32,
        seek: unsafe extern "C" fn(*mut c_void, i64) -> i64,
        with: *mut c_void,
        first: *const u8,
        size: i32,
        width: i32,
        height: i32,
    ) -> *mut RawTape;
    fn im_tape_say(tape: *mut RawTape, samples: *const f32, count: i32) -> i32;
    fn im_tape_show(tape: *mut RawTape, h264: *const u8, size: i32, whole: i32, ms: i64) -> i32;
    fn im_tape_close(tape: *mut RawTape) -> i32;
}

/// It cannot be written there, or there is no more room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotKept;

pub struct Tape {
    tape: *mut RawTape,
    /// Its address is known to `tape`.
    file: *mut File,
    /// Under another name as long as it is not whole.
    part: PathBuf,
    path: PathBuf,
    frames: u64,
}

// SAFETY: nothing in it belongs to a thread, and it is only used by one at a time.
unsafe impl Send for Tape {}

unsafe extern "C" fn write(file: *mut c_void, bytes: *const u8, size: i32) -> i32 {
    // SAFETY: it is the file of the tape that calls, and so many bytes are there.
    let (file, bytes) = unsafe {
        let size = usize::try_from(size).unwrap_or(0);
        (
            &mut *file.cast::<File>(),
            std::slice::from_raw_parts(bytes, size),
        )
    };
    if file.write_all(bytes).is_ok() { 0 } else { -1 }
}

unsafe extern "C" fn seek(file: *mut c_void, to: i64) -> i64 {
    // SAFETY: it is the file of the tape that calls.
    let file = unsafe { &mut *file.cast::<File>() };
    let to = u64::try_from(to)
        .ok()
        .and_then(|to| file.seek(SeekFrom::Start(to)).ok());
    to.and_then(|to| i64::try_from(to).ok()).unwrap_or(-1)
}

impl Tape {
    /// With pictures if there is a first one, which has to be whole, and its size. All others have to be made by
    /// the same coder.
    pub fn start(path: &Path, first: Option<(&CodedPicture, u32, u32)>) -> Result<Self, NotKept> {
        let mut name = path.file_name().ok_or(NotKept)?.to_owned();
        name.push(".part");
        let part = path.with_file_name(name);
        let file = File::create(&part).map_err(|_| NotKept)?;
        let file = Box::into_raw(Box::new(file));
        let (bytes, width, height) = first.map_or((&[][..], 0, 0), |(picture, width, height)| {
            (
                &picture.bytes[..],
                width.cast_signed(),
                height.cast_signed(),
            )
        });
        // SAFETY: the file stays at its address until the tape is closed, and the bytes are only read now.
        let tape = unsafe {
            im_tape_open(
                write,
                seek,
                file.cast(),
                if first.is_some() {
                    bytes.as_ptr()
                } else {
                    std::ptr::null()
                },
                i32::try_from(bytes.len()).unwrap_or(0),
                width,
                height,
            )
        };
        let mut kept = Self {
            tape,
            file,
            part,
            path: path.to_owned(),
            frames: 0,
        };
        if tape.is_null() {
            return Err(NotKept);
        }
        if let Some((picture, _, _)) = first
            && !kept.show(picture, 0)
        {
            return Err(NotKept);
        }
        Ok(kept)
    }

    /// 20 ms of both sides at once. `false` if it cannot be kept.
    pub fn say(&mut self, theirs: &SpeechFrame, ours: &SpeechFrame) -> bool {
        let mut both = [0.0; SPEECH_FRAME];
        for ((both, theirs), ours) in both.iter_mut().zip(theirs).zip(ours) {
            // Two loud voices must not crackle.
            *both = (theirs + ours).clamp(-1.0, 1.0);
        }
        self.frames += 1;
        // SAFETY: it is open, and so many samples are there.
        unsafe { im_tape_say(self.tape, both.as_ptr(), SPEECH_FRAME as i32) != 0 }
    }

    /// `ms` counts from the beginning.
    pub fn show(&mut self, picture: &CodedPicture, ms: u64) -> bool {
        let (Ok(size), Ok(ms)) = (i32::try_from(picture.bytes.len()), i64::try_from(ms)) else {
            return false;
        };
        // SAFETY: it is open, and so many bytes are there.
        unsafe {
            im_tape_show(
                self.tape,
                picture.bytes.as_ptr(),
                size,
                i32::from(picture.is_whole),
                ms,
            ) != 0
        }
    }

    pub fn duration_ms(&self) -> u64 {
        self.frames * SPEECH_FRAME as u64 * 1000 / u64::from(SPEECH_RATE)
    }

    /// Only now it has its name.
    pub fn finish(mut self) -> Result<PathBuf, NotKept> {
        if !self.close() {
            return Err(NotKept);
        }
        fs::rename(&self.part, &self.path).map_err(|_| NotKept)?;
        Ok(self.path.clone())
    }

    fn close(&mut self) -> bool {
        let tape = std::mem::replace(&mut self.tape, std::ptr::null_mut());
        // SAFETY: both were made by `start`, and nobody uses them after this.
        unsafe {
            let is_whole = !tape.is_null() && im_tape_close(tape) != 0;
            let file = std::mem::replace(&mut self.file, std::ptr::null_mut());
            if !file.is_null() {
                drop(Box::from_raw(file));
            }
            is_whole
        }
    }
}

impl Drop for Tape {
    fn drop(&mut self) {
        if !self.file.is_null() {
            // Nobody has finished it.
            self.close();
            let _ = fs::remove_file(&self.part);
        }
    }
}
