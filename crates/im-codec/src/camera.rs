//! What a camera sees, for a call.

use std::ffi::{CStr, CString, c_char, c_void};
use std::time::{Duration, Instant};

use crate::devices::{DeviceKind, DeviceName, chosen_device, test_devices};
use crate::{FilmPicture, Output, i420_size};

/// Pictures are made at most so large. More would only be blurred on its way.
const MOST: (u32, u32) = (640, 480);
const TEST_SIZE: (u32, u32) = (320, 240);
const TEST_EVERY: Duration = Duration::from_millis(33);

#[repr(C)]
struct RawCamera {
    _private: [u8; 0],
}

#[repr(C)]
struct RawTaken {
    width: i32,
    height: i32,
    i420: *const u8,
    rgba: *const u8,
}

unsafe extern "C" {
    fn im_camera_list(
        found: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char),
        with: *mut c_void,
    );
    fn im_camera_open(id: *const c_char, most_width: i32, most_height: i32) -> *mut RawCamera;
    fn im_camera_take(camera: *mut RawCamera, taken: *mut RawTaken) -> i32;
    fn im_camera_close(camera: *mut RawCamera);
}

/// There is none, it is used by somebody else, or we may not use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoCamera;

/// The same picture for the other side and for ourselves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    pub width: u32,
    pub height: u32,
    /// Brightness and then both colours at half the size.
    pub i420: Vec<u8>,
    pub shown: FilmPicture,
}

/// The one that the system prefers comes first. Takes a moment.
pub(crate) fn cameras(output: Output) -> Vec<DeviceName> {
    match output {
        Output::Loudspeaker => {}
        Output::Nowhere => return test_devices(),
        Output::Deaf => return Vec::new(),
    }
    unsafe extern "C" fn found(with: *mut c_void, id: *const c_char, name: *const c_char) {
        // SAFETY: `with` is the list below, and both texts end with a zero and stay for this call.
        unsafe {
            let list = &mut *with.cast::<Vec<DeviceName>>();
            let text = |text: *const c_char| CStr::from_ptr(text).to_string_lossy().into_owned();
            list.push(DeviceName {
                id: text(id),
                name: text(name),
            });
        }
    }
    let mut list: Vec<DeviceName> = Vec::new();
    // SAFETY: the list outlives the call, which is the only time it is used.
    unsafe { im_camera_list(found, (&raw mut list).cast()) };
    list
}

pub struct Camera(Kind);

enum Kind {
    Device(*mut RawCamera),
    /// A slope that wanders. How many pictures there were since then, and whether it is the second one, whose
    /// pictures are darker.
    Test(Instant, u32, bool),
}

// SAFETY: nothing in it belongs to a thread, and it is only used by one at a time.
unsafe impl Send for Camera {}

impl Camera {
    /// The chosen one, or else the first that can be used. Takes a moment, and may make the system ask the person.
    pub fn open_wanted(output: Output) -> Result<Self, NoCamera> {
        let mut list = cameras(output);
        let chosen = chosen_device(DeviceKind::Camera);
        list.sort_by_key(|one| one.id != chosen);
        list.iter()
            .find_map(|one| Self::open(output, &one.id).ok())
            .ok_or(NoCamera)
    }

    /// Takes a moment, and may make the system ask the person.
    pub fn open(output: Output, id: &str) -> Result<Self, NoCamera> {
        match output {
            Output::Loudspeaker => {}
            Output::Nowhere => return Ok(Self(Kind::Test(Instant::now(), 0, id == "test-2"))),
            Output::Deaf => return Err(NoCamera),
        }
        let id = CString::new(id).map_err(|_| NoCamera)?;
        let (width, height) = (MOST.0.cast_signed(), MOST.1.cast_signed());
        // SAFETY: the id ends with a zero.
        let camera = unsafe { im_camera_open(id.as_ptr(), width, height) };
        if camera.is_null() {
            return Err(NoCamera);
        }
        Ok(Self(Kind::Device(camera)))
    }

    /// The latest picture, or `None` if there is no new one. Never waits.
    pub fn take(&mut self) -> Result<Option<Taken>, NoCamera> {
        match &mut self.0 {
            Kind::Device(camera) => take(*camera),
            Kind::Test(since, count, is_dark) => {
                if since.elapsed() < TEST_EVERY * *count {
                    return Ok(None);
                }
                *count += 1;
                Ok(Some(test_picture(*count, *is_dark)))
            }
        }
    }
}

fn take(camera: *mut RawCamera) -> Result<Option<Taken>, NoCamera> {
    let mut taken = RawTaken {
        width: 0,
        height: 0,
        i420: std::ptr::null(),
        rgba: std::ptr::null(),
    };
    // SAFETY: the camera is open. With 1, both pictures are whole and stay until the next call; they are copied
    // before.
    unsafe {
        match im_camera_take(camera, &raw mut taken) {
            1 => {
                let (width, height) = (taken.width.unsigned_abs(), taken.height.unsigned_abs());
                let copy = |from, size| std::slice::from_raw_parts(from, size).to_vec();
                Ok(Some(Taken {
                    width,
                    height,
                    i420: copy(taken.i420, i420_size(width, height)),
                    shown: FilmPicture {
                        ms: 0,
                        width,
                        height,
                        pixels: copy(taken.rgba, width as usize * height as usize * 4),
                    },
                }))
            }
            0 => Ok(None),
            _ => Err(NoCamera),
        }
    }
}

fn test_picture(turn: u32, is_dark: bool) -> Taken {
    let (width, height) = TEST_SIZE;
    let mut i420 = vec![128; i420_size(width, height)];
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let bright =
                ((x + 4 * turn) % 256 / 2 + y * 100 / height) as u8 / if is_dark { 4 } else { 1 };
            i420[(y * width + x) as usize] = bright;
            pixels.extend([bright, bright, bright, 255]);
        }
    }
    Taken {
        width,
        height,
        i420,
        shown: FilmPicture {
            ms: 0,
            width,
            height,
            pixels,
        },
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        if let Kind::Device(camera) = self.0 {
            // SAFETY: it is open, and nobody uses it after this.
            unsafe { im_camera_close(camera) }
        }
    }
}
