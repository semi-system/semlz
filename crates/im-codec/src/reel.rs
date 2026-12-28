use std::ffi::{c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::sync::Arc;

/// The bytes of a film. They may still be on their way.
pub trait Reel: Send + Sync {
    /// Of all of them.
    fn size(&self) -> u64;
    /// Writes what is there from `place` on, and returns how much that is. Waits until there is something. 0 if nothing will
    /// come.
    fn read(&self, place: u64, to: &mut [u8]) -> usize;
    /// Nobody reads any more: whoever waits gets nothing.
    fn close(&self) {}
}

impl Reel for Vec<u8> {
    fn size(&self) -> u64 {
        self.len() as u64
    }

    fn read(&self, place: u64, to: &mut [u8]) -> usize {
        let place = usize::try_from(place).unwrap_or(usize::MAX);
        let rest = self.get(place..).unwrap_or_default();
        let count = rest.len().min(to.len());
        to[..count].copy_from_slice(&rest[..count]);
        count
    }
}

/// For `im_film_open`, with an `Arc<dyn Reel>` behind `opaque`.
///
/// # Safety
/// `opaque` has to be such a pointer, and `to` room for `wanted` bytes.
pub(crate) unsafe extern "C" fn read_reel(
    opaque: *mut c_void,
    place: i64,
    to: *mut u8,
    wanted: c_int,
) -> c_int {
    let (Ok(place), Ok(wanted)) = (u64::try_from(place), usize::try_from(wanted)) else {
        return 0;
    };
    let read = || {
        // SAFETY: the caller promises both. The room was written to before, by FFmpeg or by us.
        let (reel, to) = unsafe {
            to.write_bytes(0, wanted);
            (
                &*opaque.cast::<Arc<dyn Reel>>(),
                slice::from_raw_parts_mut(to, wanted),
            )
        };
        reel.read(place, to).min(wanted)
    };
    // Nothing may unwind into C.
    let count = catch_unwind(AssertUnwindSafe(read)).unwrap_or(0);
    c_int::try_from(count).unwrap_or(0)
}
