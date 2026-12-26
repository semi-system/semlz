//! Expected values were computed independently with OpenSSL and Python's hashlib.

use std::collections::BTreeMap;
use std::io::Write;

use aes_gcm::aead::consts::U16;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use flate2::Compression;
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use im_crypto::{
    CryptoError, MAX_INFLATED, RequestCipher, SessionKey, open_frame, random_salt, seal_password,
    sign,
};

const SESSION_KEY: &str = "AAECAwQFBgcICQoLDA0ODw==";

fn cipher() -> RequestCipher {
    RequestCipher::new(23, "device-0001", 1_766_700_000_000, "0a1b2c3d4e")
}

#[test]
fn request_cipher_matches_reference_values() {
    let cipher = cipher();
    assert_eq!(
        cipher.requester(),
        "41E17AEBD881E206712820F0A19C3FFD64C69DB94988BFDB8152E18A3397B4EB"
    );
    assert_eq!(cipher.nonce(), "0a1b2c3d4e");
    assert_eq!(
        cipher.seal(r#"{"language":"vi"}"#),
        "ZC2IrGVGiwqMc8IK0HWz6rZiYYSTwSmTVudylnmh3kQ="
    );
}

#[test]
fn signature_matches_reference_value_and_ignores_insertion_order() {
    let params: BTreeMap<_, _> = [
        ("type", "23"),
        ("imei", "device-0001"),
        ("computer_name", "PC"),
        ("client_version", "690"),
    ]
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .into();
    assert_eq!(
        sign("getserverinfo", &params),
        "1d1b829141921b031167bcac98db7fb4"
    );
}

#[test]
fn session_key_matches_reference_value() {
    let key = SessionKey::from_base64(SESSION_KEY).unwrap();
    assert_eq!(
        key.seal(r#"{"message":"Xin chào"}"#.as_bytes()),
        "jGs09498lMxCKa3/4Lc+6uRI2Ey+uDuC+wG//N/oyIk="
    );
}

#[test]
fn open_reverses_seal() {
    let text = "Đường đi 🚲".repeat(50);
    assert_eq!(
        cipher().open(&cipher().seal(&text)).unwrap(),
        text.as_bytes()
    );
    for size in [16, 32] {
        let key = SessionKey::from_base64(&BASE64.encode(vec![7; size])).unwrap();
        assert_eq!(
            key.open(&key.seal(text.as_bytes())).unwrap(),
            text.as_bytes()
        );
        assert_eq!(key.open(&key.seal(b"")).unwrap(), b"");
    }
}

#[test]
fn wrong_key_or_damaged_text_is_an_error() {
    let sealed = SessionKey::from_base64(SESSION_KEY)
        .unwrap()
        .seal(b"hello world, this is long");
    let other = SessionKey::from_base64(&BASE64.encode([9; 16])).unwrap();
    // CBC has no integrity check: a wrong key is caught by its padding almost, not quite, always.
    assert_ne!(
        other.open(&sealed).ok().as_deref(),
        Some(&b"hello world, this is long"[..])
    );
    for text in ["", "not base64!", "AAAA", "AAAAAAAAAAAAAAAAAAAAAAA="] {
        assert_eq!(other.open(text), Err(CryptoError::Malformed), "{text:?}");
    }
}

#[test]
fn session_key_rejects_other_sizes() {
    for size in [0, 15, 17, 24, 33] {
        assert!(
            SessionKey::from_base64(&BASE64.encode(vec![1; size])).is_err(),
            "{size}"
        );
    }
    assert!(SessionKey::from_base64("***").is_err());
}

#[test]
fn debug_output_hides_keys() {
    let key = format!("{:?}", SessionKey::from_base64(SESSION_KEY).unwrap());
    assert!(
        !key.contains(SESSION_KEY) && !key.contains("1, 2, 3"),
        "{key}"
    );
    assert!(!format!("{:?}", cipher()).contains("C4AE5FFA"));
}

#[test]
fn random_nonce_is_fresh_hexadecimal() {
    let (a, b) = (RequestCipher::random_nonce(), RequestCipher::random_nonce());
    assert_eq!(a.len(), 12);
    assert!(a.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')));
    assert_ne!(a, b);
}

fn encrypt(key: &[u8], plain: &[u8]) -> String {
    let (iv, aad) = ([3; 16], [4; 16]);
    let payload = Payload {
        msg: plain,
        aad: &aad,
    };
    let sealed = if key.len() == 16 {
        aes_gcm::AesGcm::<aes::Aes128, U16>::new_from_slice(key)
            .unwrap()
            .encrypt(&iv.into(), payload)
    } else {
        aes_gcm::AesGcm::<aes::Aes256, U16>::new_from_slice(key)
            .unwrap()
            .encrypt(&iv.into(), payload)
    };
    BASE64.encode([&iv[..], &aad[..], &sealed.unwrap()].concat())
}

fn gzip(plain: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(plain).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn every_frame_type_opens() {
    let body = r#"{"data":{"msgs":[]},"chữ":"ạ"}"#.as_bytes();
    assert_eq!(
        open_frame(None, 0, std::str::from_utf8(body).unwrap()).unwrap(),
        body
    );
    assert_eq!(
        open_frame(None, 1, &BASE64.encode(gzip(body))).unwrap(),
        body
    );
    for key in [vec![5; 16], vec![5; 32]] {
        assert_eq!(
            open_frame(Some(&key), 2, &encrypt(&key, &gzip(body))).unwrap(),
            body
        );
        assert_eq!(
            open_frame(Some(&key), 3, &encrypt(&key, body)).unwrap(),
            body
        );
    }
}

#[test]
fn percent_encoded_frame_opens() {
    let key = [5; 16];
    let data = encrypt(&key, b"{}")
        .replace('+', "%2B")
        .replace('/', "%2F")
        .replace('=', "%3D");
    assert_eq!(open_frame(Some(&key), 3, &data).unwrap(), b"{}");
}

#[test]
fn frame_accepts_zlib_and_raw_deflate() {
    let body = b"{\"a\":1}".repeat(20);
    let mut zlib = ZlibEncoder::new(Vec::new(), Compression::best());
    zlib.write_all(&body).unwrap();
    assert_eq!(
        open_frame(None, 1, &BASE64.encode(zlib.finish().unwrap())).unwrap(),
        body
    );
    let mut raw = DeflateEncoder::new(Vec::new(), Compression::best());
    raw.write_all(&body).unwrap();
    assert_eq!(
        open_frame(None, 1, &BASE64.encode(raw.finish().unwrap())).unwrap(),
        body
    );
}

#[test]
fn frame_with_flipped_bit_is_rejected() {
    let key = [5; 16];
    let sealed = BASE64.decode(encrypt(&key, b"{\"a\":1}")).unwrap();
    for position in 0..sealed.len() {
        let mut damaged = sealed.clone();
        damaged[position] ^= 1;
        assert!(
            open_frame(Some(&key), 3, &BASE64.encode(damaged)).is_err(),
            "byte {position}"
        );
    }
}

#[test]
fn unusable_frames_are_errors() {
    let key = [5; 16];
    assert_eq!(open_frame(None, 2, "AAAA"), Err(CryptoError::MissingKey));
    assert_eq!(
        open_frame(Some(&key), 3, &BASE64.encode([0; 47])),
        Err(CryptoError::Malformed)
    );
    assert_eq!(
        open_frame(Some(&[1; 5]), 3, &encrypt(&key, b"{}")),
        Err(CryptoError::Malformed)
    );
    assert_eq!(
        open_frame(Some(&key), 9, "{}"),
        Err(CryptoError::UnknownScheme(9))
    );
    assert_eq!(
        open_frame(None, 1, &BASE64.encode(b"not compressed")),
        Err(CryptoError::Malformed)
    );
}

#[test]
fn inflate_bomb_stops_at_limit() {
    let bomb = gzip(&vec![0; MAX_INFLATED + 1]);
    assert!(bomb.len() < 200_000);
    assert_eq!(
        open_frame(None, 1, &BASE64.encode(bomb)),
        Err(CryptoError::TooLarge)
    );
    let largest = gzip(&vec![0; MAX_INFLATED]);
    assert_eq!(
        open_frame(None, 1, &BASE64.encode(largest)).unwrap().len(),
        MAX_INFLATED
    );
}

#[test]
fn a_cipher_can_be_rebuilt_from_what_was_sent() {
    let rebuilt = RequestCipher::from_parts(cipher().requester(), cipher().nonce());
    assert_eq!(rebuilt.open(&cipher().seal("{}")).unwrap(), b"{}");
}

/// The expected value was computed with Python's hashlib and the openssl command.
#[test]
fn password_matches_an_independent_implementation() {
    let device = "00000000-0000-4000-8000-000000000000-0123456789abcdef0123456789abcdef";
    assert_eq!(
        seal_password("0900000001", device, "a1b2c3d4", "Mật khẩu 9!"),
        "bObmz6QXmva3nD2/HfP2rjrSswSRyZ7BS3hU4DYefRE="
    );
    assert_ne!(random_salt(), random_salt());
    assert_eq!(random_salt().len(), 8);
}
