mod common;

use common::{Answer, client, start};
use im_chat::{add_option, board, close_poll, create_poll, poll, save_note, share_poll, vote};
use im_model::{BoardItem, ErrorCode, PollRules};
use serde_json::{Value, json};

fn a_poll() -> Value {
    json!({"poll_id": 72, "question": " Đi đâu? ", "creator": "1000001", "created_time": 5, "closed": false, "num_vote": 2,
        "allow_multi_choices": true, "allow_add_new_option": false, "is_anonymous": false, "is_hide_vote_preview": false,
        "expired_time": 0, "options": [
            {"option_id": 1, "content": "Biển", "votes": 2, "voted": true, "voters": ["1000001", "1000002"]},
            {"option_id": 2, "content": "Núi", "votes": 0, "voted": false, "voters": []}]})
}

#[tokio::test]
async fn a_board_has_polls_and_notes() {
    let (fake, session) = start().await;
    let path = "/api/board/list";
    let note = json!({"id": "80", "params": "{\"title\":\"Mang áo ấm\"}", "creatorId": "1000002", "createTime": 7, "startTime": -1});
    let reminder = json!({"id": "81", "params": "{\"title\":\"Họp\"}", "creatorId": "1", "createTime": 7, "startTime": 99});
    let items = json!([{"boardType": 3, "data": a_poll()}, {"boardType": 1, "data": note},
        {"boardType": 1, "data": reminder}, {"boardType": 2, "data": {}}, {"boardType": 9}]);
    fake.answer(path, Answer::Data(json!({"count": 5, "items": items})));
    let items = board(&client(), &session, "9").await.unwrap();
    let [BoardItem::Poll(poll), BoardItem::Note(note)] = &items[..] else {
        panic!("{items:?}");
    };
    assert_eq!(
        (poll.id, &*poll.question, poll.voters, poll.ours),
        (72, "Đi đâu?", 2, true)
    );
    assert!(poll.rules.several && !poll.rules.extendable);
    let first = &poll.options[0];
    assert_eq!(
        (
            first.id,
            &*first.text,
            first.votes,
            first.ours,
            &*first.voters[0]
        ),
        (1, "Biển", 2, true, "1000002")
    );
    assert_eq!((&*note.id, &*note.text), ("80", "Mang áo ấm"));
    fake.answer(path, Answer::Error(-1));
    assert_eq!(board(&client(), &session, "9").await, Ok(vec![]));
}

#[tokio::test]
async fn polls_are_made_and_answered() {
    let (fake, session) = start().await;
    let device = "device-0001";
    let done = || Answer::Data(json!(""));
    let rules = PollRules {
        several: true,
        closes_ms: 99,
        ..PollRules::default()
    };
    let path = "/api/poll/create";
    fake.answer(path, done());
    let make = async |question: &str, options: &[&str]| {
        let options: Vec<_> = options.iter().map(|text| (*text).to_owned()).collect();
        create_poll(&client(), &session, "9", question, &options, &rules).await
    };
    make(" Đi đâu? ", &["Biển ", "Núi"]).await.unwrap();
    assert_eq!(
        fake.bodies(path),
        [
            json!({"group_id": "9", "question": "Đi đâu?", "options": ["Biển", "Núi"], "expired_time": 99, "pinAct": false,
            "allow_multi_choices": true, "allow_add_new_option": false, "is_hide_vote_preview": false,
            "is_anonymous": false, "poll_type": 0, "src": 1, "imei": device})
        ]
    );
    for (question, options) in [
        ("", &["a", "b"][..]),
        ("x", &["a"]),
        ("x", &["a", " a"]),
        ("x", &["a", " "]),
    ] {
        assert_eq!(make(question, options).await, Err(ErrorCode::Rejected));
    }
    assert_eq!(fake.bodies(path).len(), 1);

    fake.answer("/api/poll/detail", Answer::Data(a_poll()));
    assert_eq!(
        poll(&client(), &session, 72).await.unwrap().options.len(),
        2
    );

    fake.answer("/api/poll/vote", done());
    vote(&client(), &session, 72, &[1, 2]).await.unwrap();
    assert_eq!(
        fake.bodies("/api/poll/vote"),
        [json!({"poll_id": 72, "option_ids": [1, 2], "imei": device})]
    );
    fake.answer("/api/poll/option/add", done());
    add_option(&client(), &session, 72, " Rừng ", &[1])
        .await
        .unwrap();
    assert_eq!(
        fake.bodies("/api/poll/option/add"),
        [
            json!({"poll_id": 72, "new_options": "[{\"content\":\"Rừng\",\"voted\":false}]", "voted_option_ids": [1]})
        ]
    );
    fake.answer("/api/poll/end", done());
    close_poll(&client(), &session, 72).await.unwrap();
    assert_eq!(
        fake.bodies("/api/poll/end"),
        [json!({"poll_id": 72, "imei": device})]
    );
    fake.answer("/api/poll/share", Answer::Data(json!("")));
    share_poll(&client(), &session, 72).await.unwrap();
    assert_eq!(
        fake.bodies("/api/poll/share"),
        [json!({"poll_id": 72, "imei": device})]
    );
}

#[tokio::test]
async fn notes_are_written_and_changed() {
    let (fake, session) = start().await;
    let note = |more: Value| {
        let mut note = json!({"grid": "9", "type": 0, "color": -16_777_216, "emoji": "", "startTime": -1,
            "duration": -1, "params": "{\"title\":\"Mang áo\"}", "repeat": 0, "imei": "device-0001"});
        note.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        note
    };
    for (id, path, more) in [
        (
            None,
            "/api/board/topic/createv2",
            json!({"src": 1, "pinAct": 0}),
        ),
        (
            Some("80"),
            "/api/board/topic/updatev2",
            json!({"topicId": "80", "pinAct": 2}),
        ),
    ] {
        fake.answer(path, Answer::Data(json!({})));
        save_note(&client(), &session, "9", id, " Mang áo ")
            .await
            .unwrap();
        assert_eq!(fake.bodies(path), [note(more)]);
    }
    let empty = save_note(&client(), &session, "9", None, " ").await;
    assert_eq!(empty, Err(ErrorCode::Rejected));
}
