//! Passing messages on, and sending contact cards.

mod common;

use std::sync::Arc;

use common::{ANH, World, wait, with};
use im_model::{AccountId, ErrorCode, MessageKind, MessageRow, MessageState};
use serde_json::{Value, json};

const ME: &str = "1000001";
const PHUONG: &str = "1000003";

fn world() -> World {
    let world = World::new();
    let friends = [(ANH, "Đỗ Ngọc Ánh"), (PHUONG, "Lê Phượng")];
    world.server.add_user(ME, "An", &friends);
    world
}

fn rows(world: &World, account: AccountId, whom: &str) -> Arc<Vec<MessageRow>> {
    world.engine().message_window(&account, &with(whom))
}

/// Receives something and passes it on to someone else. Returns what they get.
fn passed_on(kind: &str, content: Value) -> Result<MessageRow, ErrorCode> {
    let world = world();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    world.server.push_other(ME, ANH, kind, content);
    wait("the message", || rows(&world, account, ANH).len() == 1);
    let local_id = rows(&world, account, ANH)[0].local_id;
    world.answer(
        world
            .engine()
            .forward(&account, vec![local_id], vec![with(PHUONG)]),
    )?;
    world.open(account, &with(PHUONG));
    wait("the result", || {
        let rows = rows(&world, account, PHUONG);
        rows.len() == 1 && rows[0].state != MessageState::Sending
    });
    let uploads = world.server.requests();
    let uploads = uploads.iter().filter(|r| r.path.ends_with("/upload"));
    assert_eq!(uploads.count(), 0, "it is at the server already");
    let row = rows(&world, account, PHUONG)[0].clone();
    assert_eq!(row.state, MessageState::Sent);
    Ok(row)
}

#[test]
fn several_are_passed_on_in_their_order_or_not_at_all() {
    let world = world();
    let account = world.sign_in(ME);
    let engine = world.engine();
    world.open(account, &with(ANH));
    for text in ["một", "hai", "ba"] {
        let sent = engine.send_text(&account, &with(ANH), text.into(), None, vec![]);
        world.answer(sent).unwrap();
    }
    wait("the messages", || {
        let rows = rows(&world, account, ANH);
        rows.len() == 3 && rows.iter().all(|row| row.state == MessageState::Sent)
    });
    let ids: Vec<_> = rows(&world, account, ANH)
        .iter()
        .map(|row| row.local_id)
        .collect();
    let mut wrong = ids.clone();
    wrong.push(9999);
    let refused = world.answer(engine.forward(&account, wrong, vec![with(PHUONG)]));
    assert_eq!(refused, Err(ErrorCode::NotFound));
    world
        .answer(engine.forward(&account, ids.clone(), vec![with(PHUONG)]))
        .unwrap();
    world.open(account, &with(PHUONG));
    wait("all of them", || rows(&world, account, PHUONG).len() == 3);
    let bodies: Vec<_> = rows(&world, account, PHUONG)
        .iter()
        .map(|row| row.body.clone())
        .collect();
    assert_eq!(bodies, ["một", "hai", "ba"]);

    world.open(account, &with(ANH));
    // One that is not there does not keep the others.
    let mut some = vec![9999];
    some.extend(&ids[..2]);
    assert_eq!(
        world.answer(engine.recall(&account, some)),
        Err(ErrorCode::NotFound)
    );
    let recalled = |n: usize| rows(&world, account, ANH)[n].recalled;
    wait("both", || {
        (recalled(0), recalled(1), recalled(2)) == (true, true, false)
    });
    world.answer(engine.hide(&account, ids)).unwrap();
    assert!(rows(&world, account, ANH).iter().all(|row| row.removed));
}

#[test]
fn what_is_at_the_server_is_passed_on_without_another_upload() {
    let photo = json!({"title": "Biển", "href": "https://p.zdn.vn/n.jpg", "thumb": "https://p.zdn.vn/t.jpg",
        "params": json!({"width": 30, "height": 20, "hd": "https://p.zdn.vn/h.jpg", "group_layout_id": 5,
            "id_in_group": 0, "total_item_in_group": 2}).to_string()});
    let row = passed_on("chat.photo", photo).unwrap();
    let sent = row.attachment.unwrap();
    assert_eq!((row.kind, &*row.body), (MessageKind::Photo, "Biển"));
    assert_eq!(
        (&*sent.url, sent.width, &*sent.album),
        ("https://p.zdn.vn/h.jpg", 30, "")
    );

    let file = |checksum: &str| {
        json!({"title": "Lịch.pdf", "href": "https://f.zdn.vn/1", "params":
            json!({"fileSize": "900", "fileExt": "pdf", "checksum": checksum}).to_string()})
    };
    let checksum = "0123456789abcdef0123456789abcdef";
    let row = passed_on("share.file", file(checksum)).unwrap();
    let sent = row.attachment.unwrap();
    assert_eq!(
        (&*sent.name, &*sent.checksum, sent.size),
        ("Lịch.pdf", checksum, 900)
    );
    assert_eq!(
        passed_on("share.file", file("null")).map(|_| ()),
        Err(ErrorCode::Rejected)
    );

    let voice = json!({"href": "https://v.zdn.vn/a.amr", "params":
        json!({"m4a": "https://v.zdn.vn/a.aac", "duration": 1500}).to_string()});
    let row = passed_on("chat.voice", voice).unwrap();
    assert_eq!(row.kind, MessageKind::Voice);
    assert_eq!(row.attachment.unwrap().duration_ms, 1500);
}

#[test]
fn words_reach_everyone_who_was_chosen() {
    let world = world();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    world.server.push(ME, ANH, "Mai nghỉ nhé");
    wait("the message", || rows(&world, account, ANH).len() == 1);
    let local_id = rows(&world, account, ANH)[0].local_id;
    let forward = |to| world.answer(world.engine().forward(&account, vec![local_id], to));
    forward(vec![with(PHUONG), with(ANH)]).unwrap();
    for whom in [ANH, PHUONG] {
        world.open(account, &with(whom));
        wait("the copy", || {
            let rows = rows(&world, account, whom);
            rows.iter()
                .any(|row| row.outgoing && row.body == "Mai nghỉ nhé")
        });
    }
    assert_eq!(forward(vec![]), Err(ErrorCode::Rejected));
}

#[test]
fn a_contact_card_carries_the_persons_code() {
    let world = world();
    let account = world.sign_in(ME);
    world.open(account, &with(ANH));
    wait("the contacts", || {
        world.engine().contacts(&account).len() >= 2
    });
    let send = |who| world.answer(world.engine().send_contact(&account, &with(ANH), who));
    send(PHUONG).unwrap();
    wait("the card", || {
        rows(&world, account, ANH)[0].state == MessageState::Sent
    });
    let row = rows(&world, account, ANH)[0].clone();
    assert_eq!((row.kind, &*row.body), (MessageKind::Contact, "Lê Phượng"));
    let requests = world.server.requests();
    let sent = requests
        .iter()
        .find(|r| r.path == "/api/message/forward")
        .unwrap();
    let info: Value = serde_json::from_str(sent.body["msgInfo"].as_str().unwrap()).unwrap();
    assert_eq!(
        info,
        json!({"contactUid": PHUONG, "qrCodeUrl": format!("https://qr.zdn.vn/{PHUONG}.jpg")})
    );
    assert_eq!(send("99"), Err(ErrorCode::NotFound));
}
