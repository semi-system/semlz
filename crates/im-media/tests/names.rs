use std::fs;

use im_media::{free_path, safe_name};

#[test]
fn names_from_others_stay_plain_names() {
    for (given, wanted) in [
        ("Lịch trình Đà Lạt.pdf", "Lịch trình Đà Lạt.pdf"),
        ("../../etc/passwd", "_.._etc_passwd"),
        (r"C:\Windows\a.exe", "C__Windows_a.exe"),
        ("a\0b\n.txt", "a_b_.txt"),
        ("con.txt", "_con.txt"),
        ("COM1", "_COM1"),
        ("console.txt", "console.txt"),
        ("tên. . ", "tên"),
        (".bashrc", "bashrc"),
        ("", "tep"),
        ("...", "tep"),
        ("ảnh\u{202e}gpj.exe", "ảnh_gpj.exe"),
    ] {
        assert_eq!(safe_name(given), wanted, "{given:?}");
    }
    let long = safe_name(&format!("{}.pdf", "đ".repeat(500)));
    assert_eq!(long.chars().count(), 120);
    assert!(long.ends_with(".pdf"));
}

#[test]
fn an_existing_file_is_not_overwritten() {
    let folder = tempfile::tempdir().unwrap();
    let path = || free_path(folder.path(), "a.tar.gz");
    assert_eq!(path(), folder.path().join("a.tar.gz"));
    fs::write(path(), "").unwrap();
    assert_eq!(path(), folder.path().join("a.tar (2).gz"));
    fs::write(path(), "").unwrap();
    assert_eq!(path(), folder.path().join("a.tar (3).gz"));
    assert_eq!(
        free_path(folder.path(), "../x").parent(),
        Some(folder.path())
    );
}
