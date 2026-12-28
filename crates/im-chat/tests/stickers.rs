mod common;

use std::io::Write;

use common::{Answer, client, start};
use im_chat::{search_stickers, sticker_packs, sticker_words, stickers_for, stickers_of};
use im_model::{ErrorCode, StickerId};
use serde_json::{Value, json};

const LIST: &str = "/api/message/sticker/category/list/v2";
const OWN: &str = "/api/message/sticker/personalized/list";

fn catalog() -> Value {
    json!([{"id": "10", "name": " Mèo ", "iconUrl": "https://z.zadn.vn/10.png"}, {"id": 11, "name": "Gấu"},
        {"id": 12, "name": "Thỏ"}, {"id": 10, "name": "lặp"}, {"id": 0}, {"name": "không mã"}])
}

#[tokio::test]
async fn packs_come_from_a_file_with_ones_own_first() {
    let (fake, session) = start().await;
    let url = session.endpoints.auth.join("/catalog.gz").unwrap();
    fake.answer(LIST, Answer::Data(json!({"dataUrl": url})));
    fake.answer(
        OWN,
        Answer::Data(json!({"sticker_cates": [{"cate_id": 12}, 11]})),
    );
    let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    packed.write_all(catalog().to_string().as_bytes()).unwrap();
    fake.answer("/catalog.gz", Answer::Raw(packed.finish().unwrap()));
    let packs = sticker_packs(&client(), &session).await.unwrap();
    let names: Vec<_> = packs.iter().map(|pack| (pack.id, &*pack.name)).collect();
    assert_eq!(names, [(12, "Thỏ"), (11, "Gấu"), (10, "Mèo")]);
    assert_eq!(fake.bodies(LIST), ["empty"]);

    // Plain works as well, and one's own list is not needed.
    fake.answer("/catalog.gz", Answer::Raw(catalog().to_string().into()));
    fake.answer(OWN, Answer::Error(1));
    assert_eq!(sticker_packs(&client(), &session).await.unwrap()[0].id, 10);
    fake.answer("/catalog.gz", Answer::Raw(b"<html>".to_vec()));
    assert_eq!(
        sticker_packs(&client(), &session).await,
        Err(ErrorCode::Rejected)
    );
}

#[tokio::test]
async fn stickers_of_a_pack_and_found_by_words() {
    let (fake, session) = start().await;
    let detail = "/api/message/sticker/category/sticker_detail";
    fake.answer(
        detail,
        Answer::Data(
            json!([{"id": 5, "cateId": 10, "type": 3}, {"id": "6", "cateId": "10"}, {"id": 0}]),
        ),
    );
    let found = [
        StickerId {
            id: 5,
            category: 10,
            style: 3,
        },
        StickerId {
            id: 6,
            category: 10,
            style: 7,
        },
    ];
    assert_eq!(stickers_of(&client(), &session, 10).await.unwrap(), found);
    assert_eq!(fake.bodies(detail), [json!({"cid": "10"})]);

    let words = "/api/message/sticker/suggest/keywords";
    let list =
        json!({"expired_time": 43200, "keywords": ["Xin Chào", ":v", " ", 5], "word_search": 4});
    fake.answer(words, Answer::Data(list));
    let known = sticker_words(&client(), &session).await.unwrap();
    assert_eq!(known, ["xin chào", ":v"]);
    let fitting = "/api/message/sticker/suggest/stickers";
    let hits =
        json!({"sugg_gif": null, "sugg_sticker": [{"sticker_id": 5, "cate_id": 10, "type": 3}]});
    fake.answer(fitting, Answer::Data(hits));
    let fit = stickers_for(&client(), &session, "xin chào").await;
    assert_eq!(fit.unwrap(), found[..1]);
    assert_eq!(
        fake.bodies(fitting),
        [json!({"keyword": "xin chào", "gif": 0, "guggy": 0, "imei": "device-0001"})]
    );

    let search = "/api/message/sticker/search";
    let hits = json!([{"sticker_id": 5, "cate_id": 10, "type": 3}, {"sticker_id": 5, "cate_id": 10, "type": 3}]);
    fake.answer(search, Answer::Data(hits));
    assert_eq!(
        search_stickers(&client(), &session, "vui").await.unwrap(),
        found[..1]
    );
    assert_eq!(
        fake.bodies(search),
        [json!({"keyword": "vui", "imei": "device-0001"})]
    );
}
