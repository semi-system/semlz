mod common;

use common::{direct, echo, fixture, group, message, person};
use im_model::{
    Arrangement, Attachment, Content, ConversationId, Label, Mention, MessageKind, MessageRow,
    MessageState, Quote, Reached, Reaction, StickerId,
};
use im_store::{IncomingMessage, Progress, ReactionEvent, Receipt, Shared, Store};

fn photo() -> Attachment {
    Attachment {
        url: "https://p.zdn.vn/a.jpg".into(),
        thumb: "https://p.zdn.vn/t.jpg".into(),
        name: "a.jpg".into(),
        size: 5_000_000_000,
        width: 1200,
        height: 800,
        duration_ms: 7,
        album: "99".into(),
        album_place: 2,
        album_count: 4,
        checksum: "0123456789abcdef0123456789abcdef".into(),
        sticker: Some(StickerId {
            id: 1,
            category: 2,
            style: 3,
        }),
    }
}

fn quote() -> Quote {
    Quote {
        kind: MessageKind::Photo,
        server_id: "5".into(),
        client_id: "6".into(),
        sender_id: "1000001".into(),
        sender_name: "Minh".into(),
        text: "Mấy giờ?".into(),
    }
}

fn reaction(server_id: &str, user: &str, icon: &str, ts_ms: i64) -> ReactionEvent {
    ReactionEvent {
        conversation: direct("7"),
        server_id: server_id.into(),
        user_id: user.into(),
        icon: icon.into(),
        mine: user == "1000001",
        ts_ms: Some(ts_ms),
    }
}

async fn rows(store: &Store, id: &ConversationId) -> Vec<MessageRow> {
    store.window(id, None, 50).await.unwrap()
}

#[tokio::test]
async fn content_survives_the_store() {
    let f = fixture();
    let a = direct("7");
    let picture = IncomingMessage {
        kind: MessageKind::Photo,
        attachment: Some(photo()),
        quote: Some(quote()),
        ..message(&a, "1", 1, "")
    };
    f.store
        .apply(vec![picture, message(&a, "2", 2, "chữ")], None)
        .await
        .unwrap();
    let rows = rows(&f.store, &a).await;
    assert_eq!(
        (rows[0].kind, &rows[0].attachment, &rows[0].quote),
        (MessageKind::Photo, &Some(photo()), &Some(quote()))
    );
    assert_eq!(
        (rows[1].kind, &rows[1].attachment, &rows[1].quote),
        (MessageKind::Text, &None, &None)
    );
}

#[tokio::test]
async fn every_kind_survives_and_the_list_names_it() {
    let f = fixture();
    let a = direct("7");
    use MessageKind::*;
    for (n, kind) in [
        Text,
        Unsupported,
        Photo,
        Sticker,
        File,
        Voice,
        Video,
        Gif,
        Link,
        Notice,
        Contact,
        Location,
        Reminder,
        BankCard,
    ]
    .into_iter()
    .enumerate()
    {
        let n = i64::try_from(n).unwrap() + 1;
        let next = IncomingMessage {
            kind,
            ..message(&a, &n.to_string(), n, "")
        };
        f.store.apply(vec![next], None).await.unwrap();
        assert_eq!(rows(&f.store, &a).await.last().unwrap().kind, kind);
        assert_eq!(f.store.conversations().await.unwrap()[0].preview_kind, kind);
    }
}

#[tokio::test]
async fn a_picture_that_was_taken_back_early_is_filled_in() {
    let f = fixture();
    let a = direct("7");
    let undo = IncomingMessage {
        recalls: Some(im_store::Recalled {
            server_id: Some("1".into()),
            client_id: None,
        }),
        ..message(&a, "2", 2, "")
    };
    let late = IncomingMessage {
        kind: MessageKind::Photo,
        attachment: Some(photo()),
        ..message(&a, "1", 1, "")
    };
    f.store.apply(vec![undo, late.clone()], None).await.unwrap();
    let row = rows(&f.store, &a).await.remove(0);
    assert_eq!(
        (row.recalled, row.kind, row.attachment),
        (true, MessageKind::Photo, Some(photo()))
    );
    assert!(
        f.store.apply(vec![late], None).await.unwrap().is_empty(),
        "only once"
    );
}

#[tokio::test]
async fn names_of_files_can_be_searched() {
    let f = fixture();
    let file = IncomingMessage {
        kind: MessageKind::File,
        attachment: Some(photo()),
        ..message(&direct("7"), "1", 1, "Kế hoạch quý 1.pdf")
    };
    f.store.apply(vec![file], None).await.unwrap();
    assert_eq!(f.store.search("ke hoach", None, 5).await.unwrap().len(), 1);
}

#[tokio::test]
async fn what_was_shared_is_found_by_its_kind() {
    let f = fixture();
    let (a, b) = (direct("7"), direct("8"));
    let of = |to, id: &str, ts, kind, body: &str| IncomingMessage {
        kind,
        attachment: (kind != MessageKind::Text).then(photo),
        ..message(to, id, ts, body)
    };
    let recall = IncomingMessage {
        recalls: Some(im_store::Recalled {
            server_id: Some("5".into()),
            client_id: None,
        }),
        ..message(&a, "9", 9, "")
    };
    let all = vec![
        of(&a, "1", 1, MessageKind::Photo, ""),
        of(
            &a,
            "2",
            2,
            MessageKind::Text,
            "xem https://example.com/x nhé",
        ),
        of(&a, "3", 3, MessageKind::Video, ""),
        of(&a, "4", 4, MessageKind::File, "a.pdf"),
        of(&a, "5", 5, MessageKind::Photo, "sẽ thu hồi"),
        of(&a, "6", 6, MessageKind::Link, "Báo"),
        of(&a, "7", 7, MessageKind::Text, "http là gì"),
        of(&b, "8", 8, MessageKind::File, "khác.pdf"),
        recall,
    ];
    f.store.apply(all, None).await.unwrap();
    let ids = async |what, limit| {
        let rows = f.store.shared(&a, what, limit).await.unwrap();
        rows.into_iter()
            .map(|row| row.server_id.unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(Shared::Pictures, 9).await,
        ["3", "1"],
        "the newest first"
    );
    assert_eq!(ids(Shared::Pictures, 1).await, ["3"]);
    assert_eq!(ids(Shared::Files, 9).await, ["4"]);
    assert_eq!(ids(Shared::Links, 9).await, ["6", "2"]);
    assert!(
        f.store
            .shared(&direct("none"), Shared::Files, 9)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn old_unsupported_messages_get_their_content() {
    let f = fixture();
    let a = direct("7");
    let old = |id: &str, ts, raw: &str| IncomingMessage {
        kind: MessageKind::Unsupported,
        raw: Some(raw.into()),
        ..message(&a, id, ts, "chưa hỗ trợ")
    };
    f.store
        .apply(vec![old("1", 1, "lạ"), old("2", 2, "ảnh")], None)
        .await
        .unwrap();
    let parse = |raw: &str| {
        (raw == "ảnh").then(|| Content {
            kind: MessageKind::Photo,
            body: "Biển".into(),
            attachment: Some(photo()),
            quote: None,
            mentions: vec![],
            styles: vec![],
        })
    };
    assert!(f.store.reparse(1, parse).await.unwrap());
    let rows = rows(&f.store, &a).await;
    assert_eq!(
        (rows[0].kind, rows[1].kind, &*rows[1].body),
        (MessageKind::Unsupported, MessageKind::Photo, "Biển")
    );
    assert_eq!(rows[1].attachment, Some(photo()));
    assert_eq!(f.store.conversations().await.unwrap()[0].preview, "Biển");
    assert_eq!(f.store.search("bien", None, 5).await.unwrap().len(), 1);
    assert_eq!(f.store.raw(rows[1].local_id).await.unwrap(), None);
    // The same reader has nothing new to say; a later one may.
    assert!(!f.store.reparse(1, |_| panic!("not again")).await.unwrap());
    assert!(!f.store.reparse(2, |_| None).await.unwrap());
}

#[tokio::test]
async fn places_on_the_phone_leave_the_captions_that_are_kept() {
    let f = fixture();
    let a = direct("7");
    let place = "content://media/external/images/media/1000000001";
    let mut picture = message(&a, "1", 1, place);
    picture.kind = MessageKind::Photo;
    picture.attachment = Some(photo());
    let mut named = picture.clone();
    (named.server_id, named.body) = ("3".into(), "[Hình ảnh]".into());
    let text = message(&direct("8"), "2", 2, place);
    let all = vec![picture, named, text];
    f.store.apply(all, None).await.unwrap();
    assert!(f.store.reparse(1, |_| None).await.unwrap());
    let kept = rows(&f.store, &a).await;
    assert_eq!(kept.len(), 2);
    for one in &kept {
        assert_eq!((&*one.body, &one.attachment), ("", &Some(photo())));
    }
    // What somebody has written stays.
    assert_eq!(rows(&f.store, &direct("8")).await[0].body, place);
    let previews = f.store.conversations().await.unwrap();
    let preview = |id: &str| {
        let of = previews.iter().find(|one| one.id.remote_id == id);
        of.unwrap().preview.clone()
    };
    assert_eq!((&*preview("7"), &*preview("8")), ("", place));
}

#[tokio::test]
async fn upgrades_from_version_2() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(vec![message(&a, "1", 1, "cũ")], None)
        .await
        .unwrap();
    let path = f.folder.path().join("store.db");
    f.store.close().await.unwrap();
    im_store::testing::back_to_version_2(&path, &f.key);
    let store = Store::open(&path, &f.key).unwrap();
    assert_eq!(&*rows(&store, &a).await[0].body, "cũ");
    store
        .apply_reactions(vec![reaction("1", "2", "/-heart", 5)], None)
        .await
        .unwrap();
    assert_eq!(rows(&store, &a).await[0].reactions.len(), 1);
}

#[tokio::test]
async fn a_reaction_may_come_before_its_message() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply_reactions(vec![reaction("1", "2", "/-heart", 5)], None)
        .await
        .unwrap();
    f.store
        .apply(vec![message(&a, "1", 1, "a")], None)
        .await
        .unwrap();
    let heart = Reaction {
        icon: "/-heart".into(),
        count: 1,
        mine: false,
    };
    assert_eq!(rows(&f.store, &a).await[0].reactions, [heart]);
}

#[tokio::test]
async fn reactions_are_counted_per_person_and_icon() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(
            vec![message(&a, "1", 1, "a"), message(&a, "2", 2, "b")],
            None,
        )
        .await
        .unwrap();
    let batch = vec![
        reaction("1", "2", "/-heart", 5),
        reaction("1", "2", "/-heart", 5),
        reaction("1", "1000001", "/-heart", 6),
        reaction("1", "3", ":>", 7),
        reaction("1", "4", "/-heart", 8),
    ];
    let changed = f.store.apply_reactions(batch.clone(), None).await.unwrap();
    assert_eq!(changed, std::slice::from_ref(&a));
    let expected = [
        Reaction {
            icon: "/-heart".into(),
            count: 3,
            mine: true,
        },
        Reaction {
            icon: ":>".into(),
            count: 1,
            mine: false,
        },
    ];
    let shown = rows(&f.store, &a).await;
    assert_eq!(shown[0].reactions, expected, "most frequent first");
    assert!(shown[1].reactions.is_empty());
    assert!(
        f.store
            .apply_reactions(batch, None)
            .await
            .unwrap()
            .is_empty(),
        "nothing new"
    );
}

#[tokio::test]
async fn a_removal_wins_over_older_additions() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(vec![message(&a, "1", 1, "a")], None)
        .await
        .unwrap();
    let count = async || rows(&f.store, &a).await[0].reactions.len();
    for (event, expected, why) in [
        (reaction("1", "2", "/-heart", 5), 1, "added"),
        (reaction("1", "2", ":>", 6), 2, "a second icon"),
        (reaction("1", "2", "", 10), 0, "all removed"),
        (reaction("1", "2", "/-heart", 5), 0, "an old one again"),
        (reaction("1", "2", "/-heart", 11), 1, "added anew"),
        (reaction("1", "2", "", 10), 1, "an old removal again"),
    ] {
        f.store.apply_reactions(vec![event], None).await.unwrap();
        assert_eq!(count().await, expected, "{why}");
    }
}

#[tokio::test]
async fn reactions_do_not_cross_conversations() {
    let f = fixture();
    let (a, b) = (direct("7"), group("7"));
    f.store
        .apply(
            vec![message(&a, "1", 1, "a"), message(&b, "1", 1, "b")],
            None,
        )
        .await
        .unwrap();
    f.store
        .apply_reactions(vec![reaction("1", "2", "/-heart", 5)], None)
        .await
        .unwrap();
    assert!(rows(&f.store, &b).await[0].reactions.is_empty());
}

#[tokio::test]
async fn a_hidden_message_does_not_come_back() {
    let f = fixture();
    let a = direct("7");
    let both = vec![message(&a, "1", 1, "còn"), message(&a, "2", 2, "xóa")];
    f.store.apply(both.clone(), None).await.unwrap();
    let id = rows(&f.store, &a).await[1].local_id;
    assert_eq!(f.store.hide(id).await.unwrap(), Some(a.clone()));
    assert!(f.store.apply(both, None).await.unwrap().is_empty());
    let left = rows(&f.store, &a).await;
    assert_eq!((left[0].removed, left[1].removed), (false, true));
    assert_eq!(f.store.conversations().await.unwrap()[0].preview, "còn");
    assert!(f.store.search("xoa", None, 5).await.unwrap().is_empty());
    assert_eq!(f.store.hide(id).await.unwrap(), None);
}

#[tokio::test]
async fn what_was_removed_can_be_brought_back() {
    let f = fixture();
    let a = direct("7");
    let both = vec![message(&a, "1", 1, "còn"), message(&a, "2", 2, "xóa")];
    f.store.apply(both.clone(), None).await.unwrap();
    let id = rows(&f.store, &a).await[1].local_id;
    let removed = async || {
        let rows = rows(&f.store, &a).await;
        rows.iter().map(|row| row.removed).collect::<Vec<_>>()
    };
    let preview = async || f.store.conversations().await.unwrap()[0].preview.clone();
    assert_eq!(f.store.hide(id).await.unwrap(), Some(a.clone()));
    assert_eq!(removed().await, [false, true]);
    // Nobody comes across it elsewhere, and it does not come twice.
    assert_eq!(preview().await, "còn");
    assert!(f.store.search("xoa", None, 5).await.unwrap().is_empty());
    assert!(f.store.apply(both.clone(), None).await.unwrap().is_empty());

    assert_eq!(f.store.bring_back(id).await.unwrap(), Some(a.clone()));
    assert_eq!(f.store.bring_back(id).await.unwrap(), None);
    assert_eq!(removed().await, [false, false]);
    assert_eq!(preview().await, "xóa");
    assert_eq!(f.store.search("xoa", None, 5).await.unwrap().len(), 1);
    assert!(f.store.apply(both.clone(), None).await.unwrap().is_empty());

    // The only ones left still have a place in the list, which does not say what they were.
    for row in rows(&f.store, &a).await {
        f.store.hide(row.local_id).await.unwrap();
    }
    assert_eq!(preview().await, "");
    // Deleting everything in the conversation deletes them as well.
    f.store.clear(&a).await.unwrap();
    assert!(rows(&f.store, &a).await.is_empty());
    assert!(f.store.conversations().await.unwrap().is_empty());
    assert!(f.store.apply(both, None).await.unwrap().is_empty());
}

#[tokio::test]
async fn what_we_send_is_stored_whole_and_can_be_retried_whole() {
    let f = fixture();
    let a = direct("7");
    let content = Content {
        kind: MessageKind::Photo,
        body: "lời kèm".into(),
        attachment: Some(photo()),
        quote: Some(quote()),
        mentions: vec![Mention {
            user_id: "5".into(),
            start: 0,
            length: 3,
        }],
        styles: vec![],
    };
    let id = f.store.insert_outgoing(&a, 10, &content, 1).await.unwrap();
    f.store
        .set_outgoing_state(10, MessageState::Failed, None)
        .await
        .unwrap();
    assert_eq!(
        f.store.retry(id, 11).await.unwrap(),
        Some((a.clone(), content.clone()))
    );
    // The server's copy knows the addresses that ours did not have yet.
    let served = Attachment {
        url: "https://p.zdn.vn/new.jpg".into(),
        ..photo()
    };
    let copy = IncomingMessage {
        kind: MessageKind::Photo,
        attachment: Some(served.clone()),
        quote: Some(Quote {
            sender_name: String::new(),
            ..quote()
        }),
        ..echo(&a, "50", 11, "lời kèm")
    };
    f.store.apply(vec![copy], None).await.unwrap();
    let rows = rows(&f.store, &a).await;
    assert_eq!(
        (rows.len(), &rows[0].attachment, &rows[0].quote),
        (1, &Some(served), &Some(quote()))
    );
}

#[tokio::test]
async fn a_message_is_found_by_its_local_id() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(vec![message(&a, "1", 1, "a")], None)
        .await
        .unwrap();
    let id = rows(&f.store, &a).await[0].local_id;
    let (conversation, row) = f.store.message(id).await.unwrap().unwrap();
    assert_eq!((conversation, &*row.body), (a.clone(), "a"));
    assert!(f.store.message(id + 1).await.unwrap().is_none());
    f.store.mark_recalled(id).await.unwrap();
    assert!(f.store.message(id).await.unwrap().unwrap().1.recalled);
}

#[tokio::test]
async fn pictures_of_people_are_shown_wherever_they_are() {
    let f = fixture();
    let (friend, crowd) = (direct("1000002"), group("9"));
    f.store
        .upsert_people(vec![
            person(friend.clone(), "Ánh"),
            person(crowd.clone(), "Nhóm"),
        ])
        .await
        .unwrap();
    let stranger = IncomingMessage {
        sender_id: "77".into(),
        ..message(&crowd, "3", 3, "c")
    };
    f.store
        .apply(
            vec![
                message(&friend, "1", 1, "a"),
                message(&crowd, "2", 2, "b"),
                stranger,
            ],
            None,
        )
        .await
        .unwrap();
    let avatar = "https://a.zdn.vn/1000002";
    let list = f.store.conversations().await.unwrap();
    assert_eq!(
        (&*list[0].avatar, &*list[1].avatar),
        ("https://a.zdn.vn/9", avatar)
    );
    assert_eq!(f.store.contacts().await.unwrap()[0].avatar, avatar);
    let rows = rows(&f.store, &crowd).await;
    assert_eq!(
        (&*rows[0].sender_avatar, &*rows[1].sender_avatar),
        (avatar, "")
    );
    // A new picture under the same name.
    let changed = im_model::Contact {
        avatar: "https://a.zdn.vn/new".into(),
        ..person(friend, "Ánh")
    };
    f.store.upsert_people(vec![changed]).await.unwrap();
    assert_eq!(
        f.store.conversations().await.unwrap()[1].avatar,
        "https://a.zdn.vn/new"
    );
}

#[tokio::test]
async fn the_last_stickers_are_remembered() {
    let f = fixture();
    let a = direct("7");
    let sticker = |id| StickerId {
        id,
        category: 1,
        style: 7,
    };
    for (n, id) in [5, 6, 5, 8].into_iter().enumerate() {
        let content = Content {
            kind: MessageKind::Sticker,
            attachment: Some(Attachment {
                sticker: Some(sticker(id)),
                ..Attachment::default()
            }),
            ..Content::default()
        };
        f.store
            .insert_outgoing(&a, n as u64 + 1, &content, n as i64)
            .await
            .unwrap();
    }
    let theirs = IncomingMessage {
        kind: MessageKind::Sticker,
        attachment: Some(Attachment {
            sticker: Some(sticker(9)),
            ..Attachment::default()
        }),
        ..message(&a, "1", 99, "")
    };
    f.store.apply(vec![theirs], None).await.unwrap();
    let recent = f.store.recent_stickers(2).await.unwrap();
    assert_eq!(recent, [sticker(8), sticker(5)]);
}

fn receipt(progress: Progress, server_id: Option<&str>, ts_ms: Option<i64>) -> Receipt {
    Receipt {
        people: vec![],
        conversation: direct("7"),
        progress,
        server_id: server_id.map(Into::into),
        ts_ms,
    }
}

#[tokio::test]
async fn our_messages_know_how_far_they_got() {
    let f = fixture();
    let a = direct("7");
    let ours = |id: &str, ts_ms| IncomingMessage {
        ts_ms,
        ..echo(&a, id, ts_ms.unsigned_abs(), "x")
    };
    f.store
        .apply(
            vec![
                ours("1", 10),
                message(&a, "2", 20, "y"),
                ours("3", 30),
                ours("4", 40),
            ],
            None,
        )
        .await
        .unwrap();
    let reached = async || {
        rows(&f.store, &a)
            .await
            .iter()
            .map(|row| row.reached)
            .collect::<Vec<_>>()
    };
    use Reached::*;
    for (news, expected) in [
        (
            receipt(Progress::Delivered, Some("4"), None),
            [Device, Server, Device, Device],
        ),
        (
            receipt(Progress::Seen, Some("3"), Some(999)),
            [Eyes, Server, Eyes, Device],
        ),
        (
            receipt(Progress::Seen, Some("1"), None),
            [Eyes, Server, Eyes, Device],
        ),
        (
            receipt(Progress::Seen, Some("unknown"), None),
            [Eyes, Server, Eyes, Device],
        ),
        (
            receipt(Progress::Seen, None, Some(40)),
            [Eyes, Server, Eyes, Eyes],
        ),
    ] {
        f.store.apply_receipts(vec![news]).await.unwrap();
        assert_eq!(reached().await, expected);
    }
    let again = f
        .store
        .apply_receipts(vec![receipt(Progress::Seen, None, Some(40))])
        .await
        .unwrap();
    assert!(again.is_empty());
    assert_eq!(
        f.store
            .latest_incoming(&a, None)
            .await
            .unwrap()
            .unwrap()
            .body,
        "y"
    );
    assert!(
        f.store
            .latest_incoming(&direct("8"), None)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn reading_elsewhere_counts_unless_something_newer_came() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(
            vec![message(&a, "1", 10, "a"), message(&a, "2", 20, "b")],
            None,
        )
        .await
        .unwrap();
    let unread = async || f.store.conversations().await.unwrap()[0].unread;
    f.store
        .apply_receipts(vec![receipt(Progress::ReadByUs, Some("1"), None)])
        .await
        .unwrap();
    assert_eq!(unread().await, 2);
    f.store
        .apply_receipts(vec![receipt(Progress::ReadByUs, Some("2"), None)])
        .await
        .unwrap();
    assert_eq!(unread().await, 0);
}

#[tokio::test]
async fn hits_tell_where_they_are_and_can_be_visited() {
    let f = fixture();
    let (a, b) = (direct("7"), group("9"));
    let many: Vec<_> = (1..=100)
        .map(|n| message(&a, &n.to_string(), n, &format!("tin {n}")))
        .collect();
    f.store.apply(many, None).await.unwrap();
    f.store
        .apply(vec![message(&b, "1", 500, "tin nhóm")], None)
        .await
        .unwrap();
    let hits = f.store.search("tin", None, 3).await.unwrap();
    assert_eq!((&hits[0].0, &hits[1].0, hits.len()), (&b, &a, 3));
    assert_eq!(f.store.search("tin", Some(&b), 9).await.unwrap().len(), 1);
    assert!(
        f.store
            .search("tin", Some(&direct("8")), 9)
            .await
            .unwrap()
            .is_empty()
    );

    let id = f.store.search("50", Some(&a), 1).await.unwrap()[0]
        .1
        .local_id;
    let around = f.store.window_around(&a, id, 10).await.unwrap();
    let bodies: Vec<_> = around.iter().map(|row| &*row.body).collect();
    assert_eq!(
        (bodies.len(), bodies[0], bodies[5], bodies[9]),
        (10, "tin 45", "tin 50", "tin 54")
    );
    assert!(
        f.store
            .window_around(&a, 9999, 10)
            .await
            .unwrap()
            .is_empty()
    );
    f.store.mark_recalled(id).await.unwrap();
    assert!(
        f.store.search("50", Some(&a), 1).await.unwrap().is_empty(),
        "taken back"
    );
}

#[tokio::test]
async fn conversations_are_arranged_as_the_user_wants() {
    let f = fixture();
    let (a, b, unheard) = (direct("7"), direct("8"), direct("9"));
    let news = vec![message(&a, "1", 1, "cũ"), message(&b, "2", 2, "mới")];
    f.store.apply(news, None).await.unwrap();
    let label = |id, name: &str| Label {
        id,
        name: name.into(),
        color: "#ff0000".into(),
    };
    let labels = vec![
        (label(2, "Nhà"), vec![a.clone()]),
        (label(1, "Việc"), vec![]),
    ];
    let pinned = Some(vec![unheard, a.clone()]);
    let muted = Some(vec![(b.clone(), i64::MAX)]);
    f.store
        .arrange(Arrangement {
            pinned,
            muted,
            labels: Some(labels),
            marked: Some(vec![a.clone()]),
            ..Arrangement::default()
        })
        .await
        .unwrap();

    let path = f.folder.path().join("store.db");
    let list = f.store.conversations().await.unwrap();
    let short: Vec<_> = list
        .iter()
        .map(|c| (&c.id, c.pinned, c.muted_until_ms, c.label))
        .collect();
    assert_eq!(short, [(&a, true, 0, Some(2)), (&b, false, i64::MAX, None)]);
    let names: Vec<_> = f
        .store
        .labels()
        .await
        .unwrap()
        .into_iter()
        .map(|l| l.name)
        .collect();
    assert_eq!(names, ["Nhà", "Việc"]);

    // Nothing said about the rest leaves it alone.
    f.store
        .arrange(Arrangement {
            pinned: Some(vec![]),
            ..Arrangement::default()
        })
        .await
        .unwrap();
    let list = f.store.conversations().await.unwrap();
    let short: Vec<_> = list
        .iter()
        .map(|c| (&c.id, c.pinned, c.muted_until_ms, c.label))
        .collect();
    assert_eq!(
        short,
        [(&b, false, i64::MAX, None), (&a, false, 0, Some(2))]
    );

    f.store.close().await.unwrap();
    im_store::testing::back_to_version_3(&path, &f.key);
    let store = Store::open(&path, &f.key).unwrap();
    assert_eq!(store.conversations().await.unwrap().len(), 2);
    assert!(store.labels().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_cleared_conversation_only_holds_what_is_new() {
    let f = fixture();
    let (a, b) = (direct("7"), direct("8"));
    let batch = vec![
        message(&a, "1", 1, "cũ một"),
        message(&a, "2", 5, "cũ hai"),
        message(&b, "3", 3, "cũ khác"),
    ];
    f.store.apply(batch.clone(), None).await.unwrap();
    f.store.clear(&a).await.unwrap();
    assert!(rows(&f.store, &a).await.is_empty());
    let list = f.store.conversations().await.unwrap();
    assert_eq!(list.iter().map(|c| &c.id).collect::<Vec<_>>(), [&b]);
    let found = f.store.search("cu", None, 10).await.unwrap();
    assert_eq!(found.len(), 1, "nothing of it is left to be found");

    // The service brings the latest one again at every connection.
    f.store.apply(batch, None).await.unwrap();
    assert!(rows(&f.store, &a).await.is_empty());
    f.store
        .apply(vec![message(&a, "4", 6, "mới")], None)
        .await
        .unwrap();
    assert_eq!(rows(&f.store, &a).await.len(), 1);
    assert_eq!(f.store.conversations().await.unwrap().len(), 2);
    f.store.clear(&direct("99")).await.unwrap();
}

#[tokio::test]
async fn a_mark_stays_until_the_conversation_is_opened() {
    let f = fixture();
    let a = direct("7");
    f.store
        .apply(vec![message(&a, "1", 1, "a")], None)
        .await
        .unwrap();
    f.store.mark_read(&a, None).await.unwrap();
    let marks = Arrangement {
        marked: Some(vec![a.clone()]),
        ..Arrangement::default()
    };
    f.store.arrange(marks).await.unwrap();
    let summary = f.store.conversations().await.unwrap().remove(0);
    assert_eq!((summary.marked, summary.unread), (true, 0));
    f.store.mark_read(&a, None).await.unwrap();
    assert!(!f.store.conversations().await.unwrap()[0].marked);
}

#[tokio::test]
async fn whoever_is_missing_in_the_list_is_no_contact_any_more() {
    use im_model::{Contact, ConversationKind};
    let f = fixture();
    let contact = |id: ConversationId, name: &str| Contact {
        id,
        name: name.into(),
        avatar: String::new(),
    };
    let (a, b) = (direct("7"), direct("8"));
    let group = ConversationId {
        kind: ConversationKind::Group,
        remote_id: "9".into(),
    };
    let all = vec![
        contact(a.clone(), "An"),
        contact(b.clone(), "Bình"),
        contact(group.clone(), "Nhóm"),
    ];
    f.store.upsert_people(all).await.unwrap();
    f.store
        .apply(vec![message(&b, "1", 1, "a")], None)
        .await
        .unwrap();
    let left = vec![contact(a.clone(), "An")];
    f.store
        .set_listed(ConversationKind::Direct, left)
        .await
        .unwrap();
    let ids = async || {
        let contacts = f.store.contacts().await.unwrap();
        contacts.into_iter().map(|c| c.id).collect::<Vec<_>>()
    };
    assert_eq!(
        ids().await,
        [a.clone(), group.clone()],
        "groups are another list"
    );
    assert_eq!(f.store.conversations().await.unwrap()[0].title, "Bình");
    let again = vec![contact(a.clone(), "An"), contact(b.clone(), "Bình")];
    f.store
        .set_listed(ConversationKind::Direct, again)
        .await
        .unwrap();
    assert_eq!(ids().await.len(), 3);
}
