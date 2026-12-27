use im_model::{OWN_NOTES, clean_name};

#[test]
fn nobody_can_take_the_name_of_our_own_notes() {
    assert_eq!(clean_name(OWN_NOTES), "notes");
    assert_eq!(
        clean_name("  Đỗ Ngọc Ánh 👨\u{200d}👩\n"),
        "Đỗ Ngọc Ánh 👨\u{200d}👩"
    );
    assert_eq!(clean_name("a\u{202e}b"), "ab");
}
