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

/// Decodes a picture, its first frame if it moves, so that it fits into the given size. It is
/// never enlarged. A size of 0 does not limit.
pub fn decode(bytes: &[u8], max_width: u32, max_height: u32) -> Result<Picture, PictureError> {
    let mut decoder = open(bytes)?;
    let orientation = decoder
        .orientation()
        .map_err(|_| PictureError::Unreadable)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(reason)?;
    let bound = |max: u32| if max == 0 { MAX_SIDE } else { max };
    let (mut room_x, mut room_y) = (bound(max_width), bound(max_height));
    if orientation.to_exif() >= 5 {
        (room_x, room_y) = (room_y, room_x);
    }
    let (width, height) = (picture.width(), picture.height());
    if width > room_x || height > room_y {
        // A quick step down to twice the size, then a careful one.
        if width / 4 > room_x || height / 4 > room_y {
            picture = picture.thumbnail(room_x * 2, room_y * 2);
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
    Ok(Picture {
        width,
        height,
        pixels,
    })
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
