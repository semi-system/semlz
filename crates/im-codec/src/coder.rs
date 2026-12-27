//! Our own pictures in a call, as H.264. Cisco's OpenH264 does it, in the very file that Cisco has built: the
//! application fetches it when somebody switches the camera on, see `packaging/openh264.json`.

use std::ffi::{c_int, c_void};
use std::path::Path;
use std::sync::Arc;

use libloading::Library;

#[repr(C)]
struct RawCoder {
    _private: [u8; 0],
}

type Create = unsafe extern "C" fn(*mut *mut c_void) -> c_int;
type Destroy = unsafe extern "C" fn(*mut c_void);

unsafe extern "C" {
    fn im_coder_open(
        create: Create,
        destroy: Destroy,
        width: c_int,
        height: c_int,
        pictures_per_second: f32,
        bits_per_second: c_int,
    ) -> *mut RawCoder;
    fn im_coder_limit(coder: *mut RawCoder, bits_per_second: c_int);
    fn im_coder_make(
        coder: *mut RawCoder,
        i420: *const u8,
        ms: i64,
        whole: c_int,
        bytes: *mut *const u8,
        is_whole: *mut c_int,
    ) -> i64;
    fn im_coder_close(coder: *mut RawCoder);
}

/// `OpenH264Version` in `openh264/codec_app_def.h`.
#[repr(C)]
#[derive(Default)]
struct Version {
    major: u32,
    minor: u32,
    revision: u32,
    reserved: u32,
}

/// Of the headers in `openh264/`. Others could mean something else by the same bytes.
const VERSION: (u32, u32) = (2, 7);

struct Functions {
    create: Create,
    destroy: Destroy,
    /// Whatever was found in it is only good for as long as it is here.
    _library: Library,
}

/// The library is missing or is another one than it should be, or a picture could not be made into H.264.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotCoded;

/// OpenH264, once it is there. Cheap to clone.
#[derive(Clone)]
pub struct OpenH264(Arc<Functions>);

impl OpenH264 {
    /// The caller has made certain that the file is the one that Cisco has published.
    pub fn load(file: &Path) -> Result<Self, NotCoded> {
        // SAFETY: the file is known by its checksum, and the types are those of the headers of its version.
        let functions = unsafe {
            let library = Library::new(file).map_err(|_| NotCoded)?;
            let version =
                library.get::<unsafe extern "C" fn(*mut Version)>(b"WelsGetCodecVersionEx\0");
            let mut found = Version::default();
            version.map_err(|_| NotCoded)?(&raw mut found);
            if (found.major, found.minor) != VERSION {
                log::error!("OpenH264 is of version {}.{}", found.major, found.minor);
                return Err(NotCoded);
            }
            let create = library.get::<Create>(b"WelsCreateSVCEncoder\0");
            let destroy = library.get::<Destroy>(b"WelsDestroySVCEncoder\0");
            Functions {
                create: *create.map_err(|_| NotCoded)?,
                destroy: *destroy.map_err(|_| NotCoded)?,
                _library: library,
            }
        };
        Ok(Self(Arc::new(functions)))
    }

    /// For pictures of this size, which has to be even.
    pub fn coder(&self, width: u32, height: u32, pace: Pace) -> Result<PictureCoder, NotCoded> {
        let is_good = |side: u32| (16..=1920).contains(&side) && side.is_multiple_of(2);
        if !is_good(width) || !is_good(height) {
            return Err(NotCoded);
        }
        // SAFETY: both functions belong to the version whose header the other side was compiled with.
        let coder = unsafe {
            im_coder_open(
                self.0.create,
                self.0.destroy,
                width.cast_signed(),
                height.cast_signed(),
                pace.pictures_per_second as f32,
                pace.bits_per_second.cast_signed(),
            )
        };
        if coder.is_null() {
            return Err(NotCoded);
        }
        Ok(PictureCoder {
            coder,
            size: i420_size(width, height),
            _library: self.clone(),
        })
    }
}

/// How much is made of how many pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    pub pictures_per_second: u32,
    pub bits_per_second: u32,
}

/// Of a picture with all of the brightness and then both colours at half the size.
pub fn i420_size(width: u32, height: u32) -> usize {
    width as usize * height as usize * 3 / 2
}

/// One picture in the form of Annex B.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodedPicture {
    pub bytes: Vec<u8>,
    /// It can be read without those before it, and has everything needed for that.
    pub is_whole: bool,
}

pub struct PictureCoder {
    coder: *mut RawCoder,
    size: usize,
    /// Dropped after `coder`.
    _library: OpenH264,
}

// SAFETY: nothing in it belongs to a thread, and it is only used by one at a time.
unsafe impl Send for PictureCoder {}

impl PictureCoder {
    /// `None` if the picture was left out to keep to the limit. The first one is always whole.
    pub fn make(
        &mut self,
        i420: &[u8],
        ms: i64,
        whole: bool,
    ) -> Result<Option<CodedPicture>, NotCoded> {
        if i420.len() != self.size {
            return Err(NotCoded);
        }
        let mut bytes = std::ptr::null();
        let mut is_whole = 0;
        // SAFETY: the picture has the size that the coder was opened for. What comes back stays until the next
        // call and is copied before.
        unsafe {
            let size = im_coder_make(
                self.coder,
                i420.as_ptr(),
                ms,
                c_int::from(whole),
                &raw mut bytes,
                &raw mut is_whole,
            );
            match usize::try_from(size) {
                Err(_) => Err(NotCoded),
                Ok(0) => Ok(None),
                Ok(size) => Ok(Some(CodedPicture {
                    bytes: std::slice::from_raw_parts(bytes, size).to_vec(),
                    is_whole: is_whole != 0,
                })),
            }
        }
    }

    /// From now on.
    pub fn limit(&mut self, bits_per_second: u32) {
        // SAFETY: it is open.
        unsafe { im_coder_limit(self.coder, bits_per_second.cast_signed()) }
    }
}

impl Drop for PictureCoder {
    fn drop(&mut self) {
        // SAFETY: it is open, and nobody uses it after this.
        unsafe { im_coder_close(self.coder) }
    }
}
