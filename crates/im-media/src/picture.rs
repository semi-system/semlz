use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, Limits};

/// Larger ones are refused: 100 megapixels take 400 MB.
const MAX_PIXELS: u64 = 100_000_000;
const MAX_SIDE: u32 = 30_000;

/// Pixels in rows from top to bottom, four bytes each: red, green and blue, already multiplied
/// by the fourth, opacity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureError {
    /// Not a picture, of an unknown kind, or damaged.
    Unreadable,
    TooLarge,
}

/// The size at which a picture is meant to be seen, without decoding it.
pub fn dimensions(bytes: &[u8]) -> Result<(u32, u32), PictureError> {
    let mut decoder = open(bytes)?;
    let (width, height) = decoder.dimensions();
    let turned = decoder
        .orientation()
        .is_ok_and(|orientation| orientation.to_exif() >= 5);
    Ok(if turned {
        (height, width)
    } else {
        (width, height)
    })
}

/// How a picture is to be shown, in pixels. A width or height of 0 does not limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Whether the frame is to be filled, which cuts off what sticks out.
    pub fill: bool,
    /// Of the corners.
    pub radius: u32,
}

/// Decodes a picture, its first frame if it moves. It is never enlarged, so a small one that is
/// to fill a frame only gets its proportions.
pub fn decode(bytes: &[u8], frame: Frame) -> Result<Picture, PictureError> {
    let mut decoder = open(bytes)?;
    let orientation = decoder
        .orientation()
        .map_err(|_| PictureError::Unreadable)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(reason)?;
    let bound = |max: u32| if max == 0 { MAX_SIDE } else { max };
    let (mut room_x, mut room_y) = (bound(frame.width), bound(frame.height));
    if orientation.to_exif() >= 5 {
        (room_x, room_y) = (room_y, room_x);
    }
    let (width, height) = (picture.width(), picture.height());
    if frame.fill && frame.width > 0 && frame.height > 0 {
        // The largest part of the picture with the proportions of the frame.
        let (w, h, x, y) = (
            u64::from(width),
            u64::from(height),
            u64::from(room_x),
            u64::from(room_y),
        );
        let part_w = w.min(h * x / y).max(1) as u32;
        let part_h = h.min(w * y / x).max(1) as u32;
        picture = picture.crop_imm((width - part_w) / 2, (height - part_h) / 2, part_w, part_h);
    }
    let (width, height) = (picture.width(), picture.height());
    if width > room_x || height > room_y {
        // A quick step down to twice the size, then a careful one.
        if width / 4 > room_x || height / 4 > room_y {
            picture = picture.thumbnail(room_x.saturating_mul(2), room_y.saturating_mul(2));
        }
        picture = picture.resize(room_x, room_y, FilterType::Triangle);
    }
    picture.apply_orientation(orientation);
    let picture = picture.into_rgba8();
    let (width, height) = picture.dimensions();
    let mut pixels = picture.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let opacity = u16::from(pixel[3]);
        if opacity < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * opacity + 127) / 255) as u8;
            }
        }
    }
    if frame.radius > 0 {
        // Measured in the frame, so a picture that will be stretched gets smaller corners.
        let scale = f64::from(width)
            / f64::from(if frame.fill {
                frame.width.max(1)
            } else {
                width
            });
        round_corners(
            &mut pixels,
            width,
            height,
            f64::from(frame.radius) * scale.min(1.0),
        );
    }
    Ok(Picture {
        width,
        height,
        pixels,
    })
}

/// As a JPEG no wider or higher than `side`. The pixels are as in [`Picture`]; whatever is transparent
/// becomes black.
pub fn to_jpeg(picture: Picture, side: u32) -> Result<Vec<u8>, PictureError> {
    let whole = image::RgbaImage::from_raw(picture.width, picture.height, picture.pixels);
    let mut whole = DynamicImage::from(whole.ok_or(PictureError::Unreadable)?);
    if whole.width() > side || whole.height() > side {
        whole = whole.thumbnail(side, side);
    }
    let mut bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85);
    whole
        .to_rgb8()
        .write_with_encoder(encoder)
        .map_err(reason)?;
    Ok(bytes)
}

/// Makes everything outside of the rounded corners transparent, with soft edges.
fn round_corners(pixels: &mut [u8], width: u32, height: u32, radius: f64) {
    let radius = radius.min(f64::from(width.min(height)) / 2.0);
    let reach = radius.ceil() as u32;
    for y in 0..reach.min(height) {
        for x in 0..reach.min(width) {
            let (dx, dy) = (radius - f64::from(x) - 0.5, radius - f64::from(y) - 0.5);
            if dx <= 0.0 || dy <= 0.0 {
                continue;
            }
            let inside = (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            for (x, y) in [
                (x, y),
                (width - 1 - x, y),
                (x, height - 1 - y),
                (width - 1 - x, height - 1 - y),
            ] {
                let at = (y as usize * width as usize + x as usize) * 4;
                for channel in &mut pixels[at..at + 4] {
                    *channel = (f64::from(*channel) * inside).round() as u8;
                }
            }
        }
    }
}

fn open(bytes: &[u8]) -> Result<impl ImageDecoder + '_, PictureError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| PictureError::Unreadable)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_PIXELS * 4 + (64 << 20));
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(reason)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return Err(PictureError::Unreadable);
    }
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(PictureError::TooLarge);
    }
    Ok(decoder)
}

fn reason(error: ImageError) -> PictureError {
    match error {
        ImageError::Limits(_) => PictureError::TooLarge,
        _ => PictureError::Unreadable,
    }
}
