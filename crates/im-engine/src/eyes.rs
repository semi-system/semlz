//! Reads what is written in pictures, one at a time, for as long as somebody looks at some.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use im_media::{Frame, Picture};
use im_model::ErrorCode;
use im_ocr::{Reader, Word};
use tokio::sync::{Mutex, oneshot};

/// Larger ones are made smaller first. A page of a book is still read, and in less than a second.
pub(crate) const LARGEST: Frame = Frame {
    width: 3000,
    height: 3000,
    fill: false,
    radius: 0,
};

#[derive(Default)]
pub(crate) struct Eyes(Arc<Mutex<Option<Reader>>>);

/// Whoever turns to the next picture does not wait for this one.
struct StopWhenDropped(Arc<AtomicBool>);

impl Drop for StopWhenDropped {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

impl Eyes {
    /// In the order in which one reads. Ends soon after nobody waits for it any more.
    pub(crate) async fn read(&self, picture: Picture) -> Result<Vec<Word>, ErrorCode> {
        let stop = StopWhenDropped(Arc::default());
        let stopped = stop.0.clone();
        let mut reader = self.0.clone().lock_owned().await;
        let read = move || {
            if reader.is_none() {
                *reader = Some(Reader::load().map_err(|_| ErrorCode::Unavailable)?);
            }
            let reader = reader.as_mut().ok_or(ErrorCode::Internal)?;
            reader.give_way();
            // The colours take four times as much, and nobody needs them any more.
            let (width, height) = (picture.width, picture.height);
            let points = grey(&picture);
            drop(picture);
            let words = reader.read(&points, width, height, &stopped);
            words.map_err(|_| ErrorCode::Rejected)
        };
        // A thread of its own, because it stays behind all others from then on.
        let (tell, told) = oneshot::channel();
        let thread = std::thread::Builder::new().name("eyes".into());
        let thread = thread.spawn(move || {
            let _ = tell.send(read());
        });
        thread.map_err(|_| ErrorCode::Internal)?;
        told.await.map_err(|_| ErrorCode::Internal)?
    }

    /// Gives back the memory. The next picture takes a moment longer.
    pub(crate) async fn close(&self) {
        *self.0.lock().await = None;
    }
}

/// On white where the picture lets something shine through.
fn grey(picture: &Picture) -> Vec<u8> {
    let points = picture.pixels.as_chunks::<4>().0;
    let point = |[red, green, blue, opacity]: &[u8; 4]| {
        let light = u32::from(*red) * 77 + u32::from(*green) * 151 + u32::from(*blue) * 28;
        let light = light / 256 + u32::from(255 - opacity);
        u8::try_from(light).unwrap_or(u8::MAX)
    };
    points.iter().map(point).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_white() {
        let picture = Picture {
            width: 4,
            height: 1,
            pixels: vec![
                0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 255, 60, 60, 60, 128,
            ],
        };
        assert_eq!(grey(&picture), [255, 0, 255, 187]);
    }
}
