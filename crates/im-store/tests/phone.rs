use im_store::testing::phone_database;
use im_store::{PhoneRow, read_phone_database};

#[test]
fn a_database_of_a_phone_is_read() {
    let row = |ts_ms, text: &str| PhoneRow {
        sender: 7,
        client_id: ts_ms + 1,
        server_id: 0,
        kind: 3,
        ts_ms,
        text: text.into(),
        more: b"\x00{}".to_vec(),
    };
    let rows = [row(30, "ba"), row(10, "một"), row(20, "hai")];
    let mut file = phone_database(&rows);
    let read = read_phone_database(file.clone(), 20).unwrap();
    assert_eq!(read, [row(20, "hai"), row(30, "ba")]);
    // As if a log were beside it.
    file[18..20].fill(2);
    assert_eq!(read_phone_database(file.clone(), 0).unwrap().len(), 3);

    for length in [0, 10, 19, 100, 5000] {
        let short = file[..length].to_vec();
        let read = read_phone_database(short, 0).unwrap_or_default();
        assert!(read.is_empty(), "{length}: {read:?}");
    }
    assert!(read_phone_database(vec![7; 9000], 0).is_err());
}
