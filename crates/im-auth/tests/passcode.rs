use std::sync::Arc;

use im_auth::{FileSecrets, Passcode, SecretStore};

#[test]
fn only_the_right_code_opens() {
    let folder = tempfile::tempdir().unwrap();
    let secrets = Arc::new(FileSecrets::new(folder.path()));
    let passcode = Passcode::new(secrets.clone());
    assert!(!passcode.is_set().unwrap());
    assert!(passcode.check("whatever").unwrap());

    passcode.set("mật mã 1").unwrap();
    assert!(passcode.is_set().unwrap());
    assert!(passcode.check("mật mã 1").unwrap());
    assert!(!passcode.check("mật mã 2").unwrap() && !passcode.check("").unwrap());
    let first = secrets.get("passcode").unwrap().unwrap();
    assert!(!first.windows(3).any(|part| part == "mã".as_bytes()));
    passcode.set("mật mã 1").unwrap();
    assert_ne!(first, secrets.get("passcode").unwrap().unwrap(), "salted");

    // Whoever breaks it has not opened it.
    for damaged in [&b""[..], &[9; 49], &[1; 20]] {
        secrets.set("passcode", damaged).unwrap();
        assert!(passcode.is_set().unwrap() && !passcode.check("mật mã 1").unwrap());
    }
    passcode.remove().unwrap();
    assert!(!passcode.is_set().unwrap());
}
