mod common;

use common::{ANH, World, wait, with};
use im_engine::{RequestId, StickerChoice};
use im_model::{AccountId, ErrorCode, MessageKind, MessageState, StickerId};

const ME: &str = "1000001";

fn choose(world: &World, account: AccountId, choice: StickerChoice) -> Vec<u32> {
    let request: RequestId = world.engine().load_stickers(&account, choice);
    world.answer(request).unwrap();
    let stickers = world.engine().take_stickers(request).unwrap();
    stickers.iter().map(|sticker| sticker.id).collect()
}

#[test]
fn stickers_can_be_chosen_and_sent() {
    let world = World::new();
    let account = world.sign_in(ME);
    let engine = world.engine();
    let count = |path: &str| {
        world
            .server
            .requests()
            .iter()
            .filter(|r| r.path.ends_with(path))
            .count()
    };
    for _ in 0..2 {
        let request = engine.load_sticker_packs(&account);
        world.answer(request).unwrap();
        let packs = engine.take_sticker_packs(request).unwrap();
        let names: Vec<_> = packs.iter().map(|pack| &*pack.name).collect();
        assert_eq!(names, ["Mèo lười", "Gấu vui vẻ", "Thỏ"]);
        assert_eq!(choose(&world, account, StickerChoice::Pack(12)).len(), 9);
    }
    assert_eq!(
        (count("/list/v2"), count("/sticker_detail")),
        (1, 1),
        "asked for once"
    );
    assert_eq!(
        choose(&world, account, StickerChoice::Words("vui".into())),
        [1105]
    );
    assert!(choose(&world, account, StickerChoice::Recent).is_empty());

    world.open(account, &with(ANH));
    let sticker = StickerId {
        id: 1203,
        category: 12,
        style: 7,
    };
    world
        .answer(engine.send_sticker(&account, &with(ANH), sticker))
        .unwrap();
    let rows = || engine.message_window(&account, &with(ANH));
    let file = rows()[0].attachment.clone().unwrap();
    assert_eq!(
        (rows()[0].kind, file.sticker),
        (MessageKind::Sticker, Some(sticker))
    );
    assert!(file.url.contains("eid=1203"));
    wait("the answer", || rows()[0].state == MessageState::Sent);
    assert_eq!(rows().len(), 1);
    assert_eq!(choose(&world, account, StickerChoice::Recent), [1203]);
}

#[test]
fn only_known_words_are_told_while_somebody_writes() {
    let world = World::new();
    let account = world.sign_in(ME);
    let fitting = |words: &str| choose(&world, account, StickerChoice::Fitting(words.into()));
    assert!(fitting("mật khẩu của tôi là 1234").is_empty());
    for words in [" Xin Chào", "xin chào"] {
        assert_eq!(fitting(words), [1207], "{words}");
    }
    let requests = world.server.requests();
    let asked = |path: &str| {
        let of = requests.iter().filter(|r| r.path.ends_with(path));
        of.map(|r| r.body["keyword"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(asked("/suggest/keywords").len(), 1);
    assert_eq!(asked("/suggest/stickers"), ["xin chào"]);
}

#[test]
fn without_a_session_only_the_recent_ones_are_there() {
    let world = World::new();
    let account = world.sign_in(ME);
    world.answer(world.engine().sign_out(&account)).unwrap();
    let request = world.engine().load_sticker_packs(&account);
    assert_eq!(world.answer(request), Err(ErrorCode::SessionExpired));
    assert!(choose(&world, account, StickerChoice::Recent).is_empty());
}
