use std::io::Cursor;

use im_media::{Frame, Picture, PictureError, dimensions};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

fn decode(bytes: &[u8], width: u32, height: u32) -> Result<Picture, PictureError> {
    let frame = Frame {
        width,
        height,
        ..Frame::default()
    };
    im_media::decode(bytes, frame)
}

fn encoded(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let picture = RgbaImage::from_fn(width, height, |x, _| {
        if x < width / 2 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let picture = match format {
        ImageFormat::Jpeg => DynamicImage::from(DynamicImage::from(picture).to_rgb8()),
        _ => picture.into(),
    };
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

#[test]
fn every_usual_kind_is_read_whatever_it_is_called() {
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Gif,
    ] {
        let bytes = encoded(40, 20, format);
        assert_eq!(dimensions(&bytes), Ok((40, 20)), "{format:?}");
        let picture = decode(&bytes, 0, 0).unwrap();
        assert_eq!(
            (picture.width, picture.height, picture.pixels.len()),
            (40, 20, 3200)
        );
        let red = &picture.pixels[..4];
        assert!(
            red[0] > 240 && red[2] < 20 && red[3] == 255,
            "{format:?}: {red:?}"
        );
    }
}

#[test]
fn a_picture_fits_and_is_never_enlarged() {
    let bytes = encoded(4000, 2000, ImageFormat::Png);
    for (room, wanted) in [
        ((400, 400), (400, 200)),
        ((0, 100), (200, 100)),
        ((9000, 9000), (4000, 2000)),
        ((3000, 3000), (3000, 1500)),
    ] {
        let picture = decode(&bytes, room.0, room.1).unwrap();
        assert_eq!((picture.width, picture.height), wanted);
        assert_eq!(picture.pixels.len(), (wanted.0 * wanted.1 * 4) as usize);
    }
}

#[test]
fn a_turned_photo_is_shown_upright() {
    // An EXIF block that says "rotate by 90 degrees", put after the start of the file.
    let exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let plain = encoded(40, 20, ImageFormat::Jpeg);
    let length = u16::try_from(exif.len() + 2).unwrap().to_be_bytes();
    let turned = [&plain[..2], b"\xff\xe1", &length, exif, &plain[2..]].concat();
    assert_eq!(dimensions(&turned), Ok((20, 40)));
    let picture = decode(&turned, 10, 0).unwrap();
    assert_eq!((picture.width, picture.height), (10, 20));
    assert!(
        picture.pixels[0] > 200,
        "red was left and is now at the top"
    );
    assert!(
        picture.pixels[picture.pixels.len() - 2] > 200,
        "blue is at the bottom"
    );
}

#[test]
fn opacity_is_multiplied_in() {
    let mut bytes = Cursor::new(Vec::new());
    let picture = RgbaImage::from_pixel(2, 2, Rgba([200, 100, 0, 128]));
    DynamicImage::from(picture)
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    assert_eq!(
        decode(&bytes.into_inner(), 0, 0).unwrap().pixels[..4],
        [100, 50, 0, 128]
    );
}

#[test]
fn what_is_no_picture_is_an_error() {
    let png = encoded(400, 200, ImageFormat::Png);
    for bytes in [
        &b""[..],
        b"<html>404</html>",
        &png[..20],
        &png[..png.len() / 2],
    ] {
        assert_eq!(
            decode(bytes, 100, 100),
            Err(PictureError::Unreadable),
            "{} bytes",
            bytes.len()
        );
    }
}

#[test]
fn a_picture_that_claims_to_be_huge_is_refused_early() {
    // The header of a PNG of 20,000 by 20,000, with a matching checksum but no content.
    let mut bytes = encoded(1, 1, ImageFormat::Png);
    bytes[16..24].copy_from_slice(&[0, 0, 0x4e, 0x20, 0, 0, 0x4e, 0x20]);
    let checksum = crc(&bytes[12..29]).to_be_bytes();
    bytes[29..33].copy_from_slice(&checksum);
    assert_eq!(decode(&bytes, 100, 100), Err(PictureError::TooLarge));
    assert_eq!(dimensions(&bytes), Err(PictureError::TooLarge));
}

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            if crc & 1 == 1 {
                crc >> 1 ^ 0xedb8_8320
            } else {
                crc >> 1
            }
        })
    })
}

#[test]
fn a_frame_is_filled_from_the_middle() {
    let bytes = encoded(400, 100, ImageFormat::Png);
    let fill = |width, height| {
        let frame = Frame {
            width,
            height,
            fill: true,
            radius: 0,
        };
        im_media::decode(&bytes, frame).unwrap()
    };
    let square = fill(50, 50);
    assert_eq!((square.width, square.height), (50, 50));
    let (first, last) = (&square.pixels[..4], &square.pixels[49 * 4..50 * 4]);
    assert!(first[0] > 240 && last[2] > 240, "both halves are there");
    let large = fill(1000, 500);
    assert_eq!(
        (large.width, large.height),
        (200, 100),
        "only the proportions"
    );
    let turned = fill(100, 400);
    assert_eq!((turned.width, turned.height), (25, 100));
}

#[test]
fn corners_are_round_and_the_rest_is_untouched() {
    let bytes = encoded(100, 60, ImageFormat::Png);
    let frame = Frame {
        radius: 10,
        ..Frame::default()
    };
    let round = im_media::decode(&bytes, frame).unwrap();
    let opacity = |x: usize, y: usize| round.pixels[(y * 100 + x) * 4 + 3];
    for (x, y) in [(0, 0), (99, 0), (0, 59), (99, 59)] {
        assert_eq!(opacity(x, y), 0);
    }
    assert_eq!(
        (
            opacity(10, 0),
            opacity(0, 10),
            opacity(50, 30),
            opacity(4, 4)
        ),
        (255, 255, 255, 255)
    );
    let plain = im_media::decode(&bytes, Frame::default()).unwrap();
    assert_eq!(
        round.pixels[20 * 400..40 * 400],
        plain.pixels[20 * 400..40 * 400]
    );
    // Even a radius that is too large makes a pill and nothing worse.
    let frame = Frame {
        radius: 5000,
        ..Frame::default()
    };
    assert_eq!(
        im_media::decode(&bytes, frame).unwrap().pixels.len(),
        24_000
    );
}
