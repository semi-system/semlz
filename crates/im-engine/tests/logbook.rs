//! In a file of its own, because a process has only one log.

mod common;

use common::{ANH, World, wait, with};
use im_engine::{LoginState, PhoneLogin};

#[test]
fn the_log_tells_what_happened_but_no_secrets() {
    let mut world = World::new();
    let file = world.folder.path().join("log.txt");
    im_engine::keep_log(&file);
    log::set_max_level(log::LevelFilter::Trace); // Not even in the finest detail.

    world
        .server
        .set_password("1000001", "0900000001", "mat-khau-bi-mat");
    for password in ["sai-bi-mat", "mat-khau-bi-mat"] {
        let who = PhoneLogin::new("0900000001", password.into());
        let login = world.engine().start_password_login(who, None);
        let state = || world.engine().login_state(login).unwrap();
        wait("the login to end", || state() != LoginState::Requesting);
    }
    let a = world.engine().account_infos()[0].id;
    let b = world.sign_in("2000001");
    for (uid, account) in [("1000001", a), ("2000001", b)] {
        wait("the queue", || world.server.queue_reads(uid) > 0);
        world.server.push(uid, ANH, "nội dung đến bí mật");
        world.engine().send_text(
            &account,
            &with(ANH),
            "nội dung gửi bí mật".into(),
            None,
            vec![],
        );
        wait("sending", || !world.server.sent_by(uid).is_empty());
        wait("both messages", || {
            world.open(account, &with(ANH)).len() == 2
        });
    }
    // Addresses of files name the people they belong to.
    let secret = world.server.put_file("tep-bi-mat", b"x".to_vec());
    let missing = secret.replace("tep-bi-mat", "thieu-bi-mat");
    for url in [&secret, &missing] {
        let saved = world
            .engine()
            .save_file(&a, url, world.folder.path(), "ten-bi-mat");
        let _ = world.answer(saved);
        let shown = world
            .engine()
            .load_picture(&a, url, im_engine::Frame::default());
        let _ = world.answer(shown);
    }
    let own = world.folder.path().join("cua-minh-bi-mat.txt");
    std::fs::write(&own, "x").unwrap();
    let sent = world
        .engine()
        .send_files(&a, &with(ANH), vec![own], String::new());
    world.answer(sent).unwrap();
    wait("the file", || {
        let requests = world.server.requests();
        requests.iter().any(|r| r.path.ends_with("/asyncfile/msg"))
    });

    world.server.expire("2000001");
    world.wait_status(b, im_engine::AccountStatus::Expired);
    world.stop();

    let log = std::fs::read_to_string(&file).unwrap();
    for expected in [
        "/api/login/loginByPasswv2: 200",
        "/api/message/sms: 200",
        "code 18017",
        "Expired",
    ] {
        assert!(log.contains(expected), "{expected:?} is missing in\n{log}");
    }
    let devices = world.server.devices();
    assert_eq!(devices.len(), 2);
    let mut secrets = vec![
        "bí mật",
        "bi-mat",
        "900000001",
        "1000001",
        "2000001",
        ANH,
        "zpw_sek",
        "user-",
        "zcid",
        "params=",
        "Ánh",
        "Bình",
    ];
    secrets.extend(devices.iter().map(String::as_str));
    let accounts = [a.to_string(), b.to_string()];
    secrets.extend(accounts.iter().map(String::as_str));
    for secret in secrets {
        assert!(!log.contains(secret), "{secret:?} is in the log");
    }
    for uid in ["1000001", "2000001"] {
        assert!(!log.contains(&im_testserver::key_of(uid)));
    }
}
