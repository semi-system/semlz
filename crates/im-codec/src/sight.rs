//! The pictures of the other side in a call.

use crate::FilmPicture;

#[repr(C)]
struct RawSight {
    _private: [u8; 0],
}

#[repr(C)]
struct RawSeen {
    width: i32,
    height: i32,
    data: *const u8,
}

unsafe extern "C" {
    fn im_sight_open() -> *mut RawSight;
    fn im_sight_look(
        sight: *mut RawSight,
        bytes: *const u8,
        size: usize,
        seen: *mut RawSeen,
    ) -> i32;
    fn im_sight_close(sight: *mut RawSight);
}

/// Decodes H.264 without holding any picture back.
pub struct Sight(*mut RawSight);

// SAFETY: nothing in it belongs to a thread, and it is only used by one at a time.
unsafe impl Send for Sight {}

#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable;

impl Sight {
    pub fn open() -> Option<Self> {
        // SAFETY: it has no conditions.
        let sight = unsafe { im_sight_open() };
        (!sight.is_null()).then_some(Self(sight))
    }

    /// `h264` is one picture, or something needed to read others, in the form of Annex B. `None` if there
    /// is nothing to see yet. After a failure only a whole picture can be read.
    pub fn look(&mut self, h264: &[u8]) -> Result<Option<FilmPicture>, Unreadable> {
        let mut seen = RawSeen {
            width: 0,
            height: 0,
            data: std::ptr::null(),
        };
        // SAFETY: the bytes are copied. With 1, `seen` holds a whole picture of its size until the next
        // call, and it is copied before.
        unsafe {
            match im_sight_look(self.0, h264.as_ptr(), h264.len(), &raw mut seen) {
                1 => {
                    let (width, height) = (seen.width.unsigned_abs(), seen.height.unsigned_abs());
                    let size = width as usize * height as usize * 4;
                    let pixels = std::slice::from_raw_parts(seen.data, size).to_vec();
                    Ok(Some(FilmPicture {
                        ms: 0,
                        width,
                        height,
                        pixels,
                    }))
                }
                0 => Ok(None),
                _ => Err(Unreadable),
            }
        }
    }
}

impl Drop for Sight {
    fn drop(&mut self) {
        // SAFETY: it is open, and nobody uses it after this.
        unsafe { im_sight_close(self.0) }
    }
}
