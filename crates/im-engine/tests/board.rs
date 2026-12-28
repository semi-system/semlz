//! Polls and notes of a group.

mod common;

use common::{ANH, World, wait};
use im_engine::{BoardAct, BoardItem, Poll, PollRules};
use im_model::{AccountId, ConversationId, ConversationKind, ErrorCode, MessageKind};

const ME: &str = "1000001";
const GROUP: &str = "9000001";

fn start() -> (World, AccountId) {
    let world = World::new();
    world
        .server
        .add_group(ME, GROUP, "Lớp cũ", &[(ANH, "Đỗ Ngọc Ánh")]);
    let account = world.sign_in(ME);
    (world, account)
}

fn act(world: &World, account: AccountId, act: BoardAct) -> Result<(), ErrorCode> {
    world.answer(world.engine().board_act(&account, GROUP, act))
}

fn board(world: &World, account: AccountId) -> Vec<BoardItem> {
    let request = world.engine().load_board(&account, GROUP);
    world.answer(request).unwrap();
    world.engine().take_board(request).unwrap()
}

#[test]
fn a_poll_is_asked_answered_and_closed() {
    let (world, account) = start();
    let place = ConversationId {
        kind: ConversationKind::Group,
        remote_id: GROUP.into(),
    };
    world
        .answer(world.engine().open_conversation(&account, &place))
        .unwrap();
    let new = BoardAct::CreatePoll {
        question: "Đi đâu?".into(),
        options: vec!["Biển".into(), "Núi".into()],
        rules: PollRules::default(),
    };
    act(&world, account, new).unwrap();
    // It comes as a message that carries the number of the poll.
    wait("the message", || {
        world.engine().message_window(&account, &place).len() == 1
    });
    let message = world.engine().message_window(&account, &place)[0].clone();
    assert_eq!(
        (message.kind, &*message.body),
        (MessageKind::Poll, "Đi đâu?")
    );
    let id = i64::try_from(message.attachment.unwrap().size).unwrap();

    let poll = || -> Poll {
        let request = world.engine().load_poll(&account, id);
        world.answer(request).unwrap();
        world.engine().take_poll(request).unwrap()
    };
    let options = vec![poll().options[1].id];
    act(
        &world,
        account,
        BoardAct::Vote {
            poll: id,
            options: options.clone(),
        },
    )
    .unwrap();
    assert!(poll().options[1].ours && poll().voters == 1);
    let text = "Rừng".to_owned();
    act(
        &world,
        account,
        BoardAct::AddOption {
            poll: id,
            text,
            chosen: options,
        },
    )
    .unwrap();
    assert_eq!(poll().options.len(), 3);
    act(&world, account, BoardAct::SharePoll(id)).unwrap();
    act(&world, account, BoardAct::ClosePoll(id)).unwrap();
    assert!(poll().closed);
    let late = BoardAct::Vote {
        poll: id,
        options: vec![],
    };
    assert_eq!(act(&world, account, late), Err(ErrorCode::Rejected));
    // What was done to it is told in words.
    wait("the notices", || {
        world.engine().message_window(&account, &place).len() == 5
    });
    let last = world.engine().message_window(&account, &place)[4].clone();
    assert_eq!(last.kind, MessageKind::Notice);
}

#[test]
fn notes_stay_on_the_board() {
    let (world, account) = start();
    let save = |id: Option<&str>, text: &str| {
        let id = id.map(Into::into);
        act(
            &world,
            account,
            BoardAct::SaveNote {
                id,
                text: text.into(),
            },
        )
        .unwrap();
    };
    save(None, "Mang áo ấm");
    let note = || match &board(&world, account)[..] {
        [BoardItem::Note(note)] => note.clone(),
        other => panic!("{other:?}"),
    };
    let id = note().id;
    save(Some(&id), "Mang áo mưa");
    assert_eq!(note().text, "Mang áo mưa");
    act(&world, account, BoardAct::RemoveNote(id)).unwrap();
    assert!(board(&world, account).is_empty());
}
