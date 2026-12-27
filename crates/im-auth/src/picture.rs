use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};
use qrcodegen::{QrCode, QrCodeEcc};

/// The standard asks for four light modules on every side.
const QUIET_ZONE: usize = 4;
/// A multiple of eight, so that every module fills whole bytes at one bit per point.
const POINTS_PER_MODULE: usize = 8;

/// Draws a sign-in code as a PNG: see "When the code changes" in docs/protocol/login.md. Tokens consist of
/// letters, digits and a few signs; anything else is not one and gives `None`.
///
/// The code lives for about ten seconds, so it carries as little error correction as possible:
/// that makes the modules larger and the phone quicker.
pub(crate) fn sign_in_code(token: &str) -> Option<Vec<u8>> {
    let known = |sign: char| sign.is_ascii_alphanumeric() || ":_-.".contains(sign);
    if token.is_empty() || !token.chars().all(known) {
        return None;
    }
    draw_code(&format!("http://zaloapp.com/qr/l?tk={token}"))
}

/// A PNG that code readers turn into this text again.
pub fn draw_code(text: &str) -> Option<Vec<u8>> {
    let code = QrCode::encode_text(text, QrCodeEcc::Low).ok()?;
    let modules = usize::try_from(code.size()).ok()?;

    // In a PNG with one bit per point a set bit is white, and each line starts with its filter.
    let width = modules + 2 * QUIET_ZONE;
    let light = vec![0xff; width];
    let mut lines = vec![light.clone(); width];
    for (y, line) in (0..code.size()).zip(&mut lines[QUIET_ZONE..]) {
        for (x, module) in (0..code.size()).zip(&mut line[QUIET_ZONE..]) {
            *module = if code.get_module(x, y) { 0x00 } else { 0xff };
        }
    }
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
    for line in &lines {
        for _ in 0..POINTS_PER_MODULE {
            packed.write_all(&[0]).ok()?;
            packed.write_all(line).ok()?;
        }
    }
    let side = u32::try_from(width * POINTS_PER_MODULE).ok()?.to_be_bytes();
    let header = [&side[..], &side, &[1, 0, 0, 0, 0]].concat();

    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    add_chunk(&mut file, b"IHDR", &header)?;
    add_chunk(&mut file, b"IDAT", &packed.finish().ok()?)?;
    add_chunk(&mut file, b"IEND", &[])?;
    Some(file)
}

fn add_chunk(file: &mut Vec<u8>, name: &[u8; 4], content: &[u8]) -> Option<()> {
    file.extend(u32::try_from(content.len()).ok()?.to_be_bytes());
    let start = file.len();
    file.extend(name);
    file.extend(content);
    let mut sum = Crc::new();
    sum.update(&file[start..]);
    file.extend(sum.sum().to_be_bytes());
    Some(())
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::ZlibDecoder;

    use super::*;

    /// Unpacks the picture and reads it with someone else's code reader.
    fn read(picture: &[u8]) -> String {
        let number = |at: usize| {
            let bytes = picture[at..at + 4].try_into().unwrap();
            u32::from_be_bytes(bytes) as usize
        };
        // 8 bytes of signature and 25 of header come before the content.
        let (side, length) = (number(16), number(33));
        assert_eq!((side, &picture[37..41]), (number(20), &b"IDAT"[..]));
        let mut points = Vec::new();
        ZlibDecoder::new(&picture[41..41 + length])
            .read_to_end(&mut points)
            .unwrap();
        let line = side / 8 + 1;
        assert_eq!(points.len(), side * line);
        let shade = |x: usize, y: usize| {
            let byte = points[y * line + 1 + x / 8];
            if byte >> (7 - x % 8) & 1 == 1 { 255 } else { 0 }
        };
        let mut image = rqrr::PreparedImage::prepare_from_greyscale(side, side, shade);
        image.detect_grids()[0].decode().unwrap().1
    }

    #[test]
    fn a_code_reader_finds_the_link_in_the_picture() {
        // Invented, but as long as a real one.
        let token = format!("zaloqr:v2_{}", "Ab3-".repeat(22));
        let picture = sign_in_code(&token).unwrap();
        assert_eq!(
            read(&picture),
            format!("http://zaloapp.com/qr/l?tk={token}")
        );
    }

    #[test]
    fn what_is_not_a_token_is_not_drawn() {
        for token in ["", "a b", "a&b=c", "a#b", "đ", &"x".repeat(5000)] {
            assert!(sign_in_code(token).is_none());
        }
    }
}
