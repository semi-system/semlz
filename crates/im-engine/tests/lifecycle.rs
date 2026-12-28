mod common;

use std::fs;
use std::time::Duration;

use common::{ANH, World, bodies, wait, with};
use im_engine::{AccountStatus, LoginState, PhoneLogin};
use im_model::{AccountId, ErrorCode};

#[test]
fn accounts_are_restored_without_a_code() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    world.server.push("1000001", ANH, "một");
    wait("the message", || {
        world.engine().conversations(&account).len() == 1
    });
    world.stop();
    world.server.push("1000001", ANH, "hai, lúc đã tắt");
    world.start();

    world.wait_status(account, AccountStatus::Online);
    assert_eq!(world.info(account).display_name, "An");
    wait("the missed message", || {
        world.engine().conversations(&account)[0].preview == "hai, lúc đã tắt"
    });
    assert_eq!(
        bodies(&world.open(account, &with(ANH))),
        ["một", "hai, lúc đã tắt"]
    );
    assert_eq!(world.info(account).unread, 2);
    assert_eq!(
        world.server.devices_of("1000001"),
        1,
        "still the same computer"
    );
}

#[test]
fn history_is_readable_without_a_network() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    world.server.push("1000001", ANH, "còn đây");
    wait("the message", || {
        world.engine().conversations(&account).len() == 1
    });
    world
        .server
        .delay_replies("1000001", Duration::from_secs(60));
    world.server.expire("1000001");
    world.restart();
    wait("the list", || {
        world.engine().conversations(&account).len() == 1
    });
    assert_eq!(bodies(&world.open(account, &with(ANH))), ["còn đây"]);
}

#[test]
fn scanning_a_known_account_reuses_its_history() {
    let world = World::new();
    let first = world.sign_in("1000001");
    world.server.push("1000001", ANH, "cũ");
    wait("the message", || {
        world.engine().conversations(&first).len() == 1
    });
    let again = world.sign_in("1000001");
    assert_eq!(again, first);
    assert_eq!(world.engine().account_infos().len(), 1);
    assert_eq!(bodies(&world.open(first, &with(ANH))), ["cũ"]);
    wait("the old connection to close", || {
        world.server.open_sockets("1000001") == 1
    });
}

#[test]
fn a_cancelled_login_leaves_nothing() {
    let world = World::new();
    let login = world.engine().start_login(None);
    wait("the code", || {
        matches!(
            world.engine().login_state(login),
            Some(LoginState::WaitingScan { .. })
        )
    });
    world.engine().cancel_login(login);
    assert_eq!(world.engine().login_state(login), None);
    world.server.scan_as("1000001");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(world.engine().account_infos().is_empty());
    assert!(!world.folder.path().join("accounts").exists());
    assert!(world.secrets.keys.lock().unwrap().is_empty());
}

#[test]
fn an_expired_account_keeps_its_history_and_can_return() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.server.push("1000001", ANH, "trước đó");
    wait("the message", || {
        world.engine().conversations(&account).len() == 1
    });
    world.server.expire("1000001");
    world.wait_status(account, AccountStatus::Expired);
    assert_eq!(bodies(&world.open(account, &with(ANH))), ["trước đó"]);
    let request = world
        .engine()
        .send_text(&account, &with(ANH), "x".into(), None, vec![]);
    assert_eq!(world.answer(request), Err(ErrorCode::SessionExpired));

    world.server.renew("1000001");
    world.server.scan_as("1000001");
    world.engine().start_login(Some(&account));
    world.wait_status(account, AccountStatus::Online);
    assert_eq!(world.engine().account_infos().len(), 1);
    assert_eq!(
        world.server.devices_of("1000001"),
        1,
        "it signs in again as the same computer"
    );
}

#[test]
fn renewing_an_account_with_someone_elses_phone_is_refused() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.server.expire("1000001");
    world.wait_status(account, AccountStatus::Expired);
    world.server.scan_as("2000001");
    let login = world.engine().start_login(Some(&account));
    wait("the refusal", || {
        world.engine().login_state(login) == Some(LoginState::Failed(ErrorCode::WrongAccount))
    });
    assert_eq!(world.engine().account_infos().len(), 1);
    assert_eq!(world.info(account).status, AccountStatus::Expired);
}

#[test]
fn signing_out_keeps_the_history_across_a_restart() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    world.server.push("1000001", ANH, "giữ lại");
    wait("the message", || {
        world.engine().conversations(&account).len() == 1
    });
    world.answer(world.engine().sign_out(&account)).unwrap();
    assert!(!world.folder_of(account).join("session.bin").exists());
    world.restart();
    world.wait_status(account, AccountStatus::Expired);
    wait("the list", || {
        world.engine().conversations(&account).len() == 1
    });
}

#[test]
fn deleting_removes_files_and_keys_of_this_account_only() {
    let mut world = World::new();
    let (a, b) = (world.sign_in("1000001"), world.sign_in("2000001"));
    world.open(a, &with(ANH));
    world.answer(world.engine().delete_data(&a)).unwrap();

    assert!(!world.folder_of(a).exists() && world.folder_of(b).exists());
    assert_eq!(world.secrets.keys.lock().unwrap().len(), 1);
    assert_eq!(world.info(b).status, AccountStatus::Online);
    assert!(world.engine().message_window(&a, &with(ANH)).is_empty());
    world.restart();
    assert_eq!(world.engine().account_infos().len(), 1);
    world.wait_status(b, AccountStatus::Online);
    assert_ne!(world.sign_in("1000001"), a, "a fresh start");
}

#[test]
fn one_broken_account_does_not_block_the_others() {
    let mut world = World::new();
    let (a, b) = (world.sign_in("1000001"), world.sign_in("2000001"));
    world.stop();
    let path = world.folder_of(a).join("store.db");
    fs::write(&path, vec![1; 8192]).unwrap();
    world.start();
    world.wait_status(b, AccountStatus::Online);
    world.wait_status(a, AccountStatus::Unavailable);
    let request = world.engine().open_conversation(&a, &with(ANH));
    assert!(world.answer(request).is_err());
    assert_eq!(
        fs::read(&path).unwrap(),
        vec![1; 8192],
        "a damaged file is left for rescue"
    );
}

#[test]
fn only_the_conversation_on_screen_is_in_memory() {
    let world = World::new();
    let (a, b) = (world.sign_in("1000001"), world.sign_in("2000001"));
    world.server.push("1000001", ANH, "a");
    world.server.push("2000001", ANH, "b");
    wait("both messages", || {
        [a, b]
            .iter()
            .all(|id| world.engine().conversations(id).len() == 1)
    });
    assert_eq!(world.open(a, &with(ANH)).len(), 1);
    assert_eq!(world.open(b, &with(ANH)).len(), 1);
    assert!(world.engine().message_window(&a, &with(ANH)).is_empty());
}

#[test]
fn a_lost_connection_heals_and_misses_nothing() {
    let world = World::new();
    let account = world.sign_in("1000001");
    world.server.drop_sockets("1000001");
    world.server.push("1000001", ANH, "trong lúc mất mạng");
    wait("the message", || {
        world.engine().conversations(&account).len() == 1
    });
    assert!(world.server.connections_made("1000001") >= 2);
}

#[test]
fn unknown_accounts_are_answered() {
    let world = World::new();
    let nobody = AccountId::random();
    let engine = world.engine();
    let requests = [
        engine.open_conversation(&nobody, &with(ANH)),
        engine.load_older(&nobody, &with(ANH)),
        engine.send_text(&nobody, &with(ANH), "x".into(), None, vec![]),
        engine.retry_send(&nobody, 1),
        engine.mark_read(&nobody, &with(ANH), true),
        engine.sign_out(&nobody),
        engine.delete_data(&nobody),
    ];
    for request in requests {
        assert_eq!(world.answer(request), Err(ErrorCode::NotFound));
    }
    assert!(engine.conversations(&nobody).is_empty());
}

fn by_password(world: &World, password: &str, renew: Option<&im_model::AccountId>) -> LoginState {
    let who = PhoneLogin::new("+84 900 000 001", password.to_owned());
    let login = world.engine().start_password_login(who, renew);
    let state = || world.engine().login_state(login).unwrap();
    wait("the login to end", || state() != LoginState::Requesting);
    state()
}

#[test]
fn a_phone_number_and_password_sign_in_too() {
    let world = World::new();
    world
        .server
        .set_password("1000001", "0900000001", "đúng rồi");

    assert_eq!(
        by_password(&world, "sai", None),
        LoginState::Refused { code: 18017 }
    );
    assert!(world.engine().account_infos().is_empty());

    assert_eq!(
        by_password(&world, "đúng rồi", None),
        LoginState::Authorized
    );
    let account = world.engine().account_infos()[0].id;
    world.wait_status(account, AccountStatus::Online);

    // The same person with the other method is the same account.
    assert_eq!(world.sign_in("1000001"), account);
    assert_eq!(world.engine().account_infos().len(), 1);
}

#[test]
fn an_ended_session_can_be_renewed_with_the_password_of_its_owner_only() {
    let world = World::new();
    let account = world.sign_in("2000001");
    world.server.expire("2000001");
    world.wait_status(account, AccountStatus::Expired);

    world.server.set_password("1000001", "0900000001", "của An");
    assert_eq!(
        by_password(&world, "của An", Some(&account)),
        LoginState::Failed(ErrorCode::WrongAccount)
    );
    world.server.renew("2000001");
    world
        .server
        .set_password("2000001", "0900000001", "của Bình");
    assert_eq!(
        by_password(&world, "của Bình", Some(&account)),
        LoginState::Authorized
    );
    world.wait_status(account, AccountStatus::Online);
}

#[test]
fn passwords_are_never_written_to_disk() {
    let mut world = World::new();
    world
        .server
        .set_password("1000001", "0900000001", "mat-khau-bi-mat");
    assert_eq!(
        by_password(&world, "mat-khau-bi-mat", None),
        LoginState::Authorized
    );
    world.stop();
    let mut folders = vec![world.folder.path().to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            for secret in [&b"mat-khau-bi-mat"[..], b"900000001"] {
                let found = bytes.windows(secret.len()).any(|part| part == secret);
                assert!(!found, "{}", path.display());
            }
        }
    }
}

#[test]
fn a_conversation_can_be_opened_right_after_the_start() {
    let mut world = World::new();
    let account = world.sign_in("1000001");
    let text = world
        .engine()
        .send_text(&account, &with(ANH), "chào".into(), None, vec![]);
    world.answer(text).unwrap();

    // The data of the account is still being opened. What was asked for last is what is shown.
    world.restart();
    let first = world.engine().open_conversation(&account, &with(ANH));
    let last = world.engine().open_conversation(&account, &with("1000009"));
    assert_eq!(world.answer(first), Err(ErrorCode::NotFound));
    assert_eq!(world.answer(last), Ok(()));
    assert!(
        world
            .engine()
            .message_window(&account, &with(ANH))
            .is_empty()
    );

    world.restart();
    assert_eq!(world.open(account, &with(ANH)).len(), 1);

    // No answer may be missing if there is nothing to open.
    world.stop();
    world.secrets.lock(true);
    world.start();
    let request = world.engine().open_conversation(&account, &with(ANH));
    assert_eq!(world.answer(request), Err(ErrorCode::Internal));
}

#[test]
fn a_restart_does_not_shorten_the_wait_after_wrong_passcodes() {
    let mut world = World::new();
    let change = world.engine().change_passcode("", "2468");
    world.answer(change).unwrap();
    let knock = |world: &World, code: &str| world.answer(world.engine().check_passcode(code));
    for _ in 0..5 {
        assert_eq!(knock(&world, "0000"), Err(ErrorCode::Rejected));
    }
    world.restart();
    assert_eq!(knock(&world, "2468"), Err(ErrorCode::RateLimited));
    assert!(world.engine().passcode_wait() > Duration::from_secs(20));
}
