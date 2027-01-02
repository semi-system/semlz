//! What messages of each type turn into: see docs/protocol/media.md.

use im_chat::{parse_messages, parse_stored};
use im_model::{MessageKind, StickerId, Style, VANISHED};
use im_store::IncomingMessage;
use serde_json::{Value, json};

fn read(kind: &str, content: Value) -> IncomingMessage {
    let entry = entry(kind, content);
    parse_messages(&json!({"msgs": [entry]}), "1000001", true).remove(0)
}

fn entry(kind: &str, content: Value) -> Value {
    json!({"msgId": "7001", "cliMsgId": "7000", "uidFrom": "1000002", "idTo": "0",
        "dName": "Ánh", "ts": "1766700000001", "msgType": kind, "content": content})
}

#[test]
fn reads_a_photo() {
    let message = read(
        "chat.photo",
        json!({"title": "Đà Lạt", "href": "https://p.zdn.vn/a.jpg", "thumb": "https://p.zdn.vn/t.jpg",
            "params": "{\"width\":\"1200\",\"height\":800,\"hd\":\"https://p.zdn.vn/hd.jpg\"}"}),
    );
    let photo = message.attachment.unwrap();
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::Photo, "Đà Lạt")
    );
    assert_eq!(
        (&*photo.url, &*photo.thumb),
        ("https://p.zdn.vn/hd.jpg", "https://p.zdn.vn/a.jpg")
    );
    assert_eq!((photo.width, photo.height), (1200, 800));
    assert!(message.raw.is_none());
}

#[test]
fn a_photo_named_like_its_file_has_no_caption() {
    let content = json!({"title": "a1b2.jpg", "href": "https://p.zdn.vn/x/a1b2.jpg", "thumb": ""});
    assert_eq!(read("chat.photo", content).body, "");
}

#[test]
fn what_applications_write_by_mistake_is_no_caption() {
    for place in [
        "content://media/external/images/media/1000000001",
        "file:///storage/emulated/0/DCIM/a.jpg",
        "/storage/emulated/0/DCIM/a.jpg",
        "[Hình ảnh]",
    ] {
        let content = json!({"title": place, "href": "https://p.zdn.vn/a.jpg"});
        assert_eq!(read("chat.photo", content).body, "", "{place}");
        let content =
            json!({"title": place, "description": "Biển", "href": "https://p.zdn.vn/a.jpg"});
        assert_eq!(read("chat.photo", content).body, "Biển");
    }
}

#[test]
fn reads_an_album_member() {
    let content = json!({"href": "https://p.zdn.vn/a.jpg",
        "params": {"group_layout_id": 1766700000000_i64, "id_in_group": 1, "total_item_in_group": 3}});
    let photo = read("chat.photo", content).attachment.unwrap();
    assert_eq!(
        (&*photo.album, photo.album_place, photo.album_count),
        ("1766700000000", 1, 3)
    );
}

#[test]
fn reads_a_file_and_completes_its_name() {
    let message = read(
        "share.file",
        json!({"title": "Báo cáo", "href": "https://f.zdn.vn/1", "params": "{\"fileSize\":\"880640\",\"fileExt\":\"pdf\"}"}),
    );
    let file = message.attachment.unwrap();
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::File, "Báo cáo.pdf")
    );
    assert_eq!((&*file.name, file.size), ("Báo cáo.pdf", 880_640));
    let whole = read(
        "chat.file",
        json!({"title": "a.PDF", "href": "https://f.zdn.vn/1", "params": {"fileExt": "pdf"}}),
    );
    assert_eq!(whole.body, "a.PDF");
}

#[test]
fn reads_a_sticker() {
    let message = read(
        "chat.sticker",
        json!("{\"id\": 26236, \"catId\": 10134, \"type\": 7}"),
    );
    let sticker = message.attachment.unwrap();
    assert_eq!(message.kind, MessageKind::Sticker);
    assert_eq!(
        sticker.sticker,
        Some(StickerId {
            id: 26236,
            category: 10134,
            style: 7
        })
    );
    assert_eq!(
        sticker.url,
        "https://zalo-api.zadn.vn/api/emoticon/sticker/webpc?eid=26236&size=130"
    );
}

#[test]
fn reads_sound_video_and_moving_pictures() {
    let voice = read(
        "chat.voice",
        json!({"href": "https://v.zdn.vn/a.amr", "params": {"m4a": "https://v.zdn.vn/a.aac", "duration": 3000}}),
    );
    let sound = voice.attachment.unwrap();
    assert_eq!(
        (voice.kind, &*sound.url, sound.duration_ms),
        (MessageKind::Voice, "https://v.zdn.vn/a.aac", 3000)
    );
    let video = read(
        "chat.video.msg",
        json!({"href": "https://v.zdn.vn/a.mp4", "thumb": "https://v.zdn.vn/t.jpg", "params": "{\"duration\":65000,\"video_width\":720,\"video_height\":1280}"}),
    );
    let film = video.attachment.unwrap();
    assert_eq!(
        (video.kind, film.duration_ms, film.width, film.height),
        (MessageKind::Video, 65_000, 720, 1280)
    );
    assert_eq!(
        read("chat.gif", json!({"href": "https://g.zdn.vn/a.gif"})).kind,
        MessageKind::Gif
    );
}

#[test]
fn whatever_else_is_recommended_is_not_a_link() {
    let link = json!({"action": "recommened.link", "title": "xem https://vi.du/1", "href": "https://vi.du/1",
        "thumb": "https://vi.du/t.png", "params": "{\"mediaTitle\":\"Ví dụ\",\"src\":\"vi.du\"}"});
    let message = read("chat.recommended", link);
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::Link, "xem https://vi.du/1")
    );
    assert_eq!(message.attachment.unwrap().name, "Ví dụ");
    let other = json!({"action": "recommened.groupcall", "title": "x", "href": "https://vi.du"});
    let message = read("chat.recommended", other);
    assert_eq!(message.kind, MessageKind::Unsupported);
    assert!(message.raw.is_some() && message.attachment.is_none());
}

#[test]
fn calls_say_who_called_and_how_it_ended() {
    let read = |action: &str, params: Value| {
        let content = json!({"action": format!("recommened.{action}"), "title": "", "params": params.to_string()});
        let message = read("chat.recommended", content);
        assert_eq!(message.kind, MessageKind::Call);
        (message.body, message.attachment.unwrap().duration_ms)
    };
    let took = json!({"isCaller": 1, "calltype": 1, "duration": 75, "reason": 0});
    assert_eq!(read("calltime", took), ("out video took".into(), 75_000));
    let missed = |by_us: i32, reason: i32| json!({"isCaller": by_us, "calltype": 0, "duration": 0, "reason": reason});
    for (by_us, reason, expected) in [
        (0, 2, "in audio missed"),
        (0, 3, "in audio declined"),
        (1, 1, "out audio busy"),
        (1, 2, "out audio unanswered"),
        (1, 3, "out audio declined"),
        (1, 4, "out audio cancelled"),
    ] {
        assert_eq!(read("misscall", missed(by_us, reason)).0, expected);
    }
    assert_eq!(read("calling", json!({})).0, "out audio took");
    assert_eq!(read("receivecall", json!({})).0, "in audio took");
}

#[test]
fn only_a_missed_call_is_news() {
    let live = |params: Value| {
        let content = json!({"action": "recommened.misscall", "params": params.to_string()});
        read("chat.recommended", content).live
    };
    assert!(live(json!({"isCaller": 0, "reason": 2})));
    assert!(!live(json!({"isCaller": 0, "reason": 3})));
}

#[test]
fn content_without_what_it_needs_is_kept_for_later() {
    for (kind, content) in [
        ("chat.photo", json!({"title": "không có địa chỉ"})),
        ("chat.photo", json!({"href": "javascript:alert(1)"})),
        ("chat.sticker", json!({"id": 0})),
        ("share.file", json!("không phải JSON")),
    ] {
        let message = read(kind, content);
        assert_eq!(message.kind, MessageKind::Unsupported, "{kind}");
        assert!(message.raw.is_some());
    }
}

#[test]
fn reads_a_quote_as_object_and_as_text() {
    let quote = json!({"ownerId": 1000001, "cliMsgId": 6000, "globalMsgId": 6001, "fromD": "Minh", "msg": "Mấy giờ?", "cliMsgType": 32, "ts": 1});
    for quote in [quote.clone(), json!(quote.to_string())] {
        let mut entry = entry("webchat", json!({"title": "3 giờ"}));
        entry["quote"] = quote;
        let message = parse_messages(&json!({"msgs": [entry]}), "1000001", true).remove(0);
        let quote = message.quote.unwrap();
        assert_eq!((message.kind, &*message.body), (MessageKind::Text, "3 giờ"));
        assert_eq!(
            (&*quote.server_id, &*quote.sender_name, &*quote.text),
            ("6001", "Minh", "Mấy giờ?")
        );
    }
    // The service often knows the original only by the number its sender gave it.
    let mut entry = entry("webchat", json!({"title": "3 giờ"}));
    entry["quote"] = json!({"ownerId": "1000001", "cliMsgId": "6000", "globalMsgId": "0", "fromD": "Minh", "msg": "Mấy giờ?"});
    let quote = parse_messages(&json!({"msgs": [entry]}), "1000001", true)
        .remove(0)
        .quote;
    let quote = quote.expect("a quote");
    assert_eq!(
        (&*quote.server_id, &*quote.client_id, &*quote.text),
        ("", "6000", "Mấy giờ?")
    );
    assert!(read("webchat", json!("không trích dẫn")).quote.is_none());
}

#[test]
fn a_stored_original_is_read_again() {
    let photo = entry("chat.photo", json!({"href": "https://p.zdn.vn/a.jpg"}));
    let content = parse_stored(&photo.to_string()).unwrap();
    assert_eq!(content.kind, MessageKind::Photo);
    assert_eq!(content.attachment.unwrap().url, "https://p.zdn.vn/a.jpg");
    assert!(parse_stored(&entry("chat.unknown", json!({})).to_string()).is_none());
    assert!(parse_stored("hỏng").is_none());
}

#[test]
fn a_notice_says_what_happened() {
    let content = json!({"action": "show.profile", "title": "Lời nhắc mới", "description": "Họp nhóm lúc 14:00",
        "href": "https://a.zadn.vn/x.png", "params": "{}"});
    let message = read("chat.ecard", content);
    assert_eq!(message.kind, MessageKind::Notice);
    assert_eq!(message.body, "Lời nhắc mới\nHọp nhóm lúc 14:00");
    assert!(message.attachment.is_none() && message.raw.is_none());
    assert_eq!(read("chat.ecard", json!({})).kind, MessageKind::Unsupported);
}

#[test]
fn a_card_leads_to_the_person_and_a_place_to_a_map() {
    let card = json!({"action": "recommened.user", "title": "Ngô Thanh Tùng", "href": "https://zalo.me/abc",
        "thumb": "https://a.zadn.vn/x.jpg", "params": "1000005", "description": "{\"qrCodeUrl\":\"https://q.zdn.vn/x\"}"});
    let message = read("chat.recommended", card);
    let person = message.attachment.unwrap();
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::Contact, "Ngô Thanh Tùng")
    );
    assert_eq!(
        (&*person.url, &*person.thumb),
        ("https://zalo.me/abc#uid=1000005", "https://a.zadn.vn/x.jpg")
    );

    let place = |latitude: Value| {
        json!({"action": "", "title": "", "href": "", "description": "1 Tràng Tiền, Hà Nội",
            "params": json!({"latitude": latitude, "longitude": "105.857"}).to_string()})
    };
    let message = read("chat.location.new", place(json!("21.0245")));
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::Location, "1 Tràng Tiền, Hà Nội")
    );
    let map = "https://www.google.com/maps/search/?api=1&query=21.0245,105.857";
    assert_eq!(message.attachment.unwrap().url, map);
    for wrong in [json!("21&x=1"), json!(91), json!(null)] {
        assert_eq!(
            read("chat.location.new", place(wrong)).kind,
            MessageKind::Unsupported
        );
    }
}

#[test]
fn a_poll_carries_its_number() {
    let params = |id: &Value| {
        json!({"pollId": id, "question": "Đi đâu?", "msg": {"vi": "An đã bình chọn", "en": "An voted"}})
            .to_string()
    };
    let read = |action: &str, id: &Value| {
        read(
            "group.poll",
            json!({"action": action, "params": params(id)}),
        )
    };
    let new = read("create", &json!(72));
    assert_eq!((new.kind, &*new.body), (MessageKind::Poll, "Đi đâu?"));
    assert_eq!(new.attachment.unwrap().size, 72);
    let changed = read("vote", &json!(72));
    assert_eq!(
        (changed.kind, &*changed.body),
        (MessageKind::Notice, "An đã bình chọn")
    );
    assert_eq!(read("create", &json!("x")).kind, MessageKind::Unsupported);
}

#[test]
fn a_poll_is_from_whoever_asked() {
    let from = |uid: i64| {
        let params = json!({"pollId": 72, "question": "Đi đâu?", "uid": uid}).to_string();
        let mut entry = entry("group.poll", json!({"action": "create", "params": params}));
        entry["uidFrom"] = json!("0");
        entry["idTo"] = json!("9");
        let message = parse_messages(&json!({"groupMsgs": [entry]}), "1000001", true).remove(0);
        (message.sender_id, message.outgoing)
    };
    assert_eq!(from(1_000_001), ("1000001".into(), true));
    assert_eq!(from(1_000_002), ("1000002".into(), false));
}

#[test]
fn what_only_the_service_can_draw_is_named() {
    let params =
        json!({"customMsg": {"msg": {"vi": "Tài khoản ngân hàng", "en": "Bank card"}}}).to_string();
    let message = read(
        "chat.webcontent",
        json!({"action": "zinstant.bankcard", "params": params}),
    );
    assert_eq!(message.kind, MessageKind::Drawn);
    assert_eq!(message.body, "Tài khoản ngân hàng");
    assert_eq!(
        read("chat.webcontent", json!({"action": "x"})).kind,
        MessageKind::Unsupported
    );
    let params = json!({"pcItem": {"data_url": "https://z.zadn.vn/x"}}).to_string();
    let card = json!({"action": "zinstant.bankcard", "params": params});
    let message = read("chat.webcontent", card);
    assert_eq!(message.kind, MessageKind::BankCard);
    assert_eq!(message.attachment.unwrap().url, "https://z.zadn.vn/x");
    let removed =
        json!({"action": "msginfo.actionlist", "title": "An đã xóa lời nhắc", "params": "{}"});
    assert_eq!(read("webchat", removed).kind, MessageKind::Notice);
}

#[test]
fn places_that_the_service_left_open_are_filled() {
    let read = |words: &str, marked: Value| {
        let written = json!({"msg": {"vi": words}, "highLightsV2": marked});
        let params = json!({"customMsg": written}).to_string();
        read("chat.webcontent", json!({"params": params})).body
    };
    let marked = json!([{"dpn": "Họp dự án", "uid": ""}, {"dpn": "10:00"}]);
    assert_eq!(
        read("Nhắc hẹn: %1$s – %2$s\nXem trên điện thoại", marked.clone()),
        "Nhắc hẹn: Họp dự án\n10:00\nXem trên điện thoại"
    );
    assert_eq!(
        read("%2$s, %1$s, 100% và %x", marked),
        "10:00, Họp dự án, 100% và %x"
    );
    assert_eq!(read("Nhắc hẹn: %1$s", json!([])), "Nhắc hẹn:");
    assert_eq!(read("Nhắc hẹn: %", Value::Null), "Nhắc hẹn: %");
}

#[test]
fn a_new_reminder_says_what_and_when() {
    let event = |act: &str, start: Value| {
        let data = json!({"startTime": start, "params": {"title": "Họp dự án"}}).to_string();
        let action = json!({"act": act, "act_type": "oneone", "data": data}).to_string();
        json!({"title": "Nhắc hẹn mới", "description": "x", "params": json!({"actions": [{"data": action}]}).to_string()})
    };
    let message = read(
        "chat.ecard",
        event("create_reminder11", json!(1_766_800_000_000_i64)),
    );
    let what = message.attachment.unwrap();
    assert_eq!(
        (message.kind, &*what.name, what.size),
        (MessageKind::Reminder, "Họp dự án", 1_766_800_000_000)
    );
    for other in [
        event("remove_reminder11", json!(1)),
        event("create_reminder11", json!(0)),
    ] {
        assert_eq!(read("chat.ecard", other).kind, MessageKind::Notice);
    }
}

#[test]
fn styled_text_says_which_part_looks_how() {
    let styled = |styles: Value| {
        let params = json!({"styles": styles, "ver": 0}).to_string();
        let content = json!({"action": "rtf", "title": "đậm và đỏ", "params": params});
        let message = read("webchat", content);
        assert_eq!(
            (message.kind, &*message.body),
            (MessageKind::Text, "đậm và đỏ")
        );
        message.styles
    };
    let red = Style {
        start: 7,
        length: 2,
        look: "b,c_db342e".into(),
    };
    assert_eq!(
        styled(json!([{"start": 7, "len": 2, "st": "b,c_db342e"}])),
        [red]
    );
    // Nothing that could be more than a name of a look, and nothing without letters.
    let nonsense = json!([{"start": 0, "len": 2, "st": "b\"><img src=x>"}, {"start": 0, "len": 0, "st": "b"},
        {"start": 0, "len": 1, "st": ""}, {"start": 0, "len": 1}, 5]);
    assert_eq!(styled(nonsense), []);
    let many = Value::from_iter((0..500).map(|n| json!({"start": n, "len": 1, "st": "b"})));
    assert_eq!(styled(many).len(), 200);
}

#[test]
fn a_task_is_shown_with_what_is_to_be_done() {
    let task = |action: &str, params: Value| {
        read("chat.todo", json!({"action": action, "params": params}))
    };
    let params =
        json!({"id": 7, "content": "Gửi báo cáo\ncho Ánh", "creator": "1000002", "assignees": []});
    let message = task("todo.create", json!(params.to_string()));
    assert_eq!(message.kind, MessageKind::Notice);
    assert_eq!(message.body, "☑ Gửi báo cáo\ncho Ánh");
    assert_eq!(
        task("todo.remind", params.clone()).body,
        "☑ Gửi báo cáo\ncho Ánh"
    );
    assert_eq!(task("todo.delete", params).body, "🗑 Gửi báo cáo\ncho Ánh");
    assert_eq!(
        task("todo.create", json!({"content": " "})).kind,
        MessageKind::Unsupported
    );
}

#[test]
fn a_message_that_vanished_says_so() {
    let message = read("chat.vanish", json!({}));
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::Unsupported, VANISHED)
    );
}

#[test]
fn a_post_of_a_page_is_a_link_with_what_belongs_to_it() {
    let head = json!({"type": "l.a.header.full", "title": "Tin trong ngày", "description": "Ba mục", "thumb": "https://p.zdn.vn/t.jpg",
        "href": "https://oa.zalo.me/a", "action": "action.open.inapp"});
    let child =
        |title: &str, href: &str| json!({"type": "l.a.child.full", "title": title, "href": href});
    let post = json!([
        head,
        child("Thời tiết", "https://oa.zalo.me/b"),
        child("Lạ", "javascript:x"),
        child("", "https://oa.zalo.me/c")
    ]);
    for content in [post.clone(), json!(post.to_string())] {
        let message = read("chat.list.action", content);
        assert_eq!(message.kind, MessageKind::Link);
        assert_eq!(message.body, "Ba mục\nThời tiết: https://oa.zalo.me/b\nLạ");
        let link = message.attachment.unwrap();
        assert_eq!(
            (&*link.name, &*link.url, &*link.thumb),
            (
                "Tin trong ngày",
                "https://oa.zalo.me/a",
                "https://p.zdn.vn/t.jpg"
            )
        );
    }
    let message = read(
        "chat.list.action",
        json!([{"type": "l.a.header.only", "title": "Chào bạn"}]),
    );
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::Notice, "Chào bạn"),
        "nothing to open"
    );
    assert_eq!(
        read("chat.list.action", json!([])).kind,
        MessageKind::Unsupported
    );
}

#[test]
fn cards_of_pages_and_sticker_packs_are_recognized() {
    let card = json!({"action": "recommened.vip", "title": "Cửa hàng", "href": "https://zalo.me/123", "params": "{\"mediaTitle\":\"x\"}"});
    let message = read("chat.recommended", card);
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::Contact, "Cửa hàng")
    );
    assert_eq!(message.attachment.unwrap().url, "https://zalo.me/123");
    let pack = json!({"action": "recommened.stickerset", "title": "Mèo", "href": "https://zalo.me/s/1", "params": "{\"id\":1}"});
    let message = read("chat.recommended", pack);
    assert_eq!((message.kind, &*message.body), (MessageKind::Link, "Mèo"));
}

#[test]
fn the_newer_drawings_keep_their_words_elsewhere() {
    let written =
        json!({"customMsg": {"msg": {"vi": "Đơn hàng %1$s"}, "highLightsV2": [{"dpn": "A1"}]}});
    for content in [
        json!({"params": written.to_string()}),
        json!({"zinstant_data": written}),
        json!({"zinstant_data": written.to_string()}),
    ] {
        let message = read("chat.webcontent.v2", content);
        assert_eq!(
            (message.kind, &*message.body),
            (MessageKind::Drawn, "Đơn hàng A1")
        );
    }
    assert_eq!(
        read("chat.webcontent.v2", json!({"zinstant_data": {}})).kind,
        MessageKind::Unsupported
    );
}

#[test]
fn a_bill_to_split_says_what_for_and_how_much() {
    let card = |about: serde_json::Value| {
        let params = json!({
            "customMsg": {"msg": {"vi": "[Yêu cầu chia tiền nhóm]", "en": "[Bill split request]"}},
            "pcItem": {"bundle_data": json!({"card_info": about}).to_string(), "data_url": "https://z.zadn.vn/x"}
        });
        read(
            "chat.webcontent",
            json!({"action": "zinstant.split_bill_card", "params": params.to_string()}),
        )
    };
    let bill = card(json!({"card_id": "x", "reason": "Trà sữa\n chiều nay", "money": 166_667}));
    assert_eq!(bill.kind, MessageKind::Drawn);
    assert_eq!(bill.body, "[Yêu cầu chia tiền nhóm]\nTrà sữa chiều nay");
    let about = bill.attachment.unwrap();
    assert_eq!((&*about.name, about.size), ("bill", 166_667));
    // Without an amount it is only named.
    let unknown = card(json!({"reason": "Trà sữa"}));
    assert_eq!(unknown.body, "[Yêu cầu chia tiền nhóm]");
    assert_eq!(unknown.attachment, None);
}
