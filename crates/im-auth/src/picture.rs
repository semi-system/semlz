use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};
use qrcodegen::{QrCode, QrCodeEcc};

/// The empty frame that readers need, in modules.
const BORDER: i32 = 4;
const SCALE: usize = 6;
const LONGEST_TOKEN: usize = 512;

/// Draws the code for a token that came without a picture: see "Khi mã đổi" in
/// docs/protocol/login.md. `None` if it does not look like a token.
pub(crate) fn code_picture(token: &str) -> Option<Vec<u8>> {
    let plain = |byte: u8| byte.is_ascii_graphic() && !b"&#?".contains(&byte);
    if token.is_empty() || token.len() > LONGEST_TOKEN || !token.bytes().all(plain) {
        return None;
    }
    let content = format!("http://zaloapp.com/qr/l?tk={token}");
    let code = QrCode::encode_text(&content, QrCodeEcc::Medium).ok()?;
    let modules = -BORDER..code.size() + BORDER;
    let mut rows = Vec::new();
    for y in modules.clone() {
        // Every line of a picture starts with the filter it uses: none.
        let mut row = vec![0];
        for x in modules.clone() {
            let shade = if code.get_module(x, y) { 0 } else { 255 };
            row.extend([shade; SCALE]);
        }
        for _ in 0..SCALE {
            rows.extend_from_slice(&row);
        }
    }
    let side = u32::try_from(modules.count() * SCALE).ok()?;
    png(side, &rows)
}

/// A square picture in shades of grey, one byte per point.
fn png(side: u32, rows: &[u8]) -> Option<Vec<u8>> {
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
    packed.write_all(rows).ok()?;
    let packed = packed.finish().ok()?;

    let mut header = Vec::new();
    header.extend(side.to_be_bytes());
    header.extend(side.to_be_bytes());
    header.extend([8, 0, 0, 0, 0]); // Eight bits of grey, the usual packing, not interlaced.

    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, content) in [
        (b"IHDR", &header),
        (b"IDAT", &packed),
        (b"IEND", &Vec::new()),
    ] {
        let mut sum = Crc::new();
        sum.update(name);
        sum.update(content);
        file.extend(u32::try_from(content.len()).ok()?.to_be_bytes());
        file.extend(name);
        file.extend(content);
        file.extend(sum.sum().to_be_bytes());
    }
    Some(file)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::ZlibDecoder;

    use super::*;

    /// Reads the picture with someone else's code reader.
    fn read(picture: &[u8]) -> String {
        let number = |at: usize| {
            let bytes = picture[at..at + 4].try_into().unwrap();
            u32::from_be_bytes(bytes) as usize
        };
        let side = number(16);
        assert_eq!(side, number(20));
        // 8 bytes of signature, 25 of header, then the length and name of the content.
        let length = number(33);
        assert_eq!(&picture[37..41], b"IDAT");
        let mut rows = Vec::new();
        ZlibDecoder::new(&picture[41..41 + length])
            .read_to_end(&mut rows)
            .unwrap();
        assert_eq!(rows.len(), side * (side + 1));
        let mut image = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
            rows[y * (side + 1) + x + 1]
        });
        image.detect_grids()[0].decode().unwrap().1
    }

    #[test]
    fn the_picture_says_what_the_phone_expects() {
        let token =
            "zaloqr:v2_DZ1DIqmkC2unDpaoDJ4rD3GtEJKpBZKpOpXcDMOqOcOpP3HaE3anDJXZOpCqD3GuD3XXD6Cu";
        let picture = code_picture(token).unwrap();
        assert_eq!(
            read(&picture),
            format!("http://zaloapp.com/qr/l?tk={token}")
        );
    }

    #[test]
    fn strange_tokens_are_not_drawn() {
        for token in ["", "a b", "a&b=c", "a#b", "đ", &"x".repeat(513)] {
            assert!(code_picture(token).is_none(), "{token}");
        }
    }
}
