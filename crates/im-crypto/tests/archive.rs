use std::ops::ControlFlow;

use im_crypto::CryptoError;
use im_crypto::archive::{Archive, ArchiveKey, phone};

fn files() -> Vec<(String, Vec<u8>)> {
    // Larger than what is encrypted at a time, and nothing that packs well.
    let mut state = 1_u32;
    let mut noise = |length: usize| -> Vec<u8> {
        let next = |_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        (0..length).map(next).collect()
    };
    vec![
        ("12.db".into(), noise(150_000)),
        (String::new(), noise(10)),
        ("group_9.db".into(), vec![]),
        ("13.db".into(), noise(3_000)),
    ]
}

fn unpacked(archive: &Archive, largest: usize) -> Result<Vec<(String, Vec<u8>)>, CryptoError> {
    let mut all = Vec::new();
    archive.unpack(largest, |name, file| {
        all.push((name.to_owned(), file));
        ControlFlow::Continue(())
    })?;
    Ok(all)
}

#[test]
fn what_the_phone_has_sealed_is_opened() {
    let key = ArchiveKey::random().unwrap();
    let kept = key.to_text().unwrap();
    let key = ArchiveKey::from_text(&kept).unwrap();
    let (secret, file) = phone::seal(&key.public().unwrap(), &files());
    let sum = phone::checksum(&file);
    let archive = key.open(&secret, &sum, file.clone()).unwrap();
    assert_eq!(archive.len(), 4);
    assert_eq!(unpacked(&archive, 1 << 20).unwrap(), files());
    let mut first = 0;
    let stopped = archive.unpack(1 << 20, |_, file| {
        first += file.len();
        ControlFlow::Break(())
    });
    assert_eq!((stopped, first), (Ok(()), 150_000));
    assert_eq!(unpacked(&archive, 1_000), Err(CryptoError::TooLarge));
    assert!(key.open(&secret, "", file.clone()).is_ok(), "no checksum");

    let refused = |secret: &str, sum: &str, file: &[u8]| {
        let opened = key.open(secret, sum, file.to_vec());
        opened
            .and_then(|archive| unpacked(&archive, 1 << 20))
            .is_err()
    };
    assert!(refused(&secret, &sum.replace(['0', '1'], "2"), &file));
    assert!(refused(&secret, "abc", &file));
    assert!(refused("AAAA", "", &file) && refused("?", "", &file));
    let other = ArchiveKey::random().unwrap();
    assert!(other.open(&secret, "", file.clone()).is_err());
    for length in [0, 5, 40, 100, file.len() / 2] {
        assert!(refused(&secret, "", &file[..length]), "{length}");
    }
    let mut damaged = file;
    damaged[90_000] ^= 1;
    assert!(refused(&secret, "", &damaged));
}
