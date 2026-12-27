//! docs/protocol/transfer.md. The values of the first test come from the library of the official client, as another project
//! recorded them with invented keys.

use im_crypto::transfer::{Field, TransferKey, TransferSession, fields, phone, pieces};

const OURS: &str = "1046031a351a98df07a10748f8b290af1456f51e5fe2c976e54a23bf5ba17a42";
const OURS_PUBLIC: &str = "05f79f8eec06523a2d2f36a7b21ed0b69e9a4a17c6e1c1494ccef333c83776a96d";
const ONCE: &str = "f0edd5dbd22e2b974f28fedce80d82d70a74097aaee205ab528674b73ea55e5b";
const ONCE_PUBLIC: &str = "05a5bfc64d7d7aef38378a7e2e94a838025fa45b79f48238bf10bfefa4d9205732";
const FIRST: &str = "0a20d4ff4f2702ee6fdd2f3ec339217951a0888de8941b07898313be4d178b20238b127d31a615a2f31c9af1f1de20e5400c14bb28cd0b503144f8e528765826a4181e0a014ca78612b315c8845ece52a02910e01a7dc31457a2c285d2b032c3fc91a1b75b2033b5de7884e7f485db39f199be397937dd2700c0c7f0944255bf4256fa991fa88910b4679bf3a9144bb275479a1cf8eac29dedac8051ae230727b11a40620c5840e36513e7af7e8576ddc55a8609b6a3dbbbf92cf61907912e53c0cfb9b86ed3948e9085a0ddb4433c73b5bf62db5f6a966f2acea34f35c7fd06820702222105fd24ee78334b022be0b7975416303a90287876083e946a10e8c52de4a97a52442a355b194c4d46ecf34fe81fb0cbc15db21205a719ff6ad17472ae236457f928fdc47190afbbbd3f0cf7de944a292dc4f80025a0e705fb300138d2a1c4acf2ecd5ace201";
const MESSAGE: &str = "6be0b83b3251992be1359a4d852b10c23a15110aa3928083f88abbb030364ec67cd8857836825d30d03eefe99ead923a2cb0db8881b340e32a3fa74ab792f1928a052a409ac852ca9a8726c55466bb16f0710ece0fadf3";

fn hex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes().chunks(2);
    let digits = digits.map(|two| std::str::from_utf8(two).unwrap());
    digits
        .map(|two| u8::from_str_radix(two, 16).unwrap())
        .collect()
}

fn key(text: &str) -> TransferKey {
    TransferKey::from_secret(hex(text).try_into().unwrap())
}

#[test]
fn pieces_of_the_official_library_are_opened() {
    let (ours, once) = (key(OURS), key(ONCE));
    assert_eq!(ours.public().to_vec(), hex(OURS_PUBLIC));
    assert_eq!(once.public().to_vec(), hex(ONCE_PUBLIC));
    let (session, extra) = TransferSession::open(&hex(FIRST), &ours, &once).unwrap();
    assert_eq!(extra, b"ZALO_SYNC2_META_VECTOR_V1");
    let message = session.read(&hex(MESSAGE)).unwrap();
    assert_eq!(message, b"ZALO_SYNC2_MESSAGE_CHUNK_V1");
}

#[test]
fn whatever_was_changed_on_the_way_is_refused() {
    let (ours, once) = (key(OURS), key(ONCE));
    let first = hex(FIRST);
    for place in 0..first.len() {
        let mut damaged = first.clone();
        damaged[place] ^= 1;
        let opened = TransferSession::open(&damaged, &ours, &once);
        assert!(opened.is_err(), "byte {place}");
        assert!(TransferSession::open(&first[..place], &ours, &once).is_err());
    }
    let other = TransferKey::random().unwrap();
    assert!(TransferSession::open(&first, &ours, &other).is_err());
    assert!(TransferSession::open(&first, &other, &once).is_err());
    let (session, _) = TransferSession::open(&first, &ours, &once).unwrap();
    let message = hex(MESSAGE);
    for place in 0..message.len() {
        let mut damaged = message.clone();
        damaged[place] ^= 1;
        assert!(session.read(&damaged).is_err(), "byte {place}");
        assert!(session.read(&message[..place]).is_err());
    }
}

#[test]
fn the_phone_of_the_tests_speaks_the_same() {
    let (ours, once) = (
        TransferKey::random().unwrap(),
        TransferKey::random().unwrap(),
    );
    let (first, theirs) = phone::begin(&ours.public(), &once.public(), b"");
    let (session, extra) = TransferSession::open(&first, &ours, &once).unwrap();
    assert!(extra.is_empty());
    let sealed = phone::write(&theirs, "Chào".as_bytes());
    assert_eq!(session.read(&sealed).unwrap(), "Chào".as_bytes());
}

#[test]
fn files_and_records_are_taken_apart() {
    let file = [phone::piece(b"abc"), phone::piece(b""), phone::piece(b"de")].concat();
    assert_eq!(pieces(&file).unwrap(), [&b"abc"[..], b"", b"de"]);
    assert_eq!(pieces(b"").unwrap(), [] as [&[u8]; 0]);
    for end in [1, 5, file.len() - 1] {
        assert!(pieces(&file[..end]).is_err());
    }
    let record = [phone::number(1, 300), phone::bytes(2, b"xy")].concat();
    let read: Result<Vec<_>, _> = fields(&record).collect();
    assert_eq!(
        read.unwrap(),
        [(1, Field::Number(300)), (2, Field::Bytes(b"xy"))]
    );
    let end = record.len() - 1;
    assert!(fields(&record[..end]).any(|field| field.is_err()));
    // A number without an end, and a length beyond everything.
    assert!(fields(&[8, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1]).any(|f| f.is_err()));
    assert!(fields(&[18, 255, 255, 255, 255, 15]).any(|f| f.is_err()));
}
