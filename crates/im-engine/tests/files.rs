//! Pictures and files on their way out.

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use common::{ANH, World, bodies, wait, with};
use im_engine::{AccountStatus, Frame};
use im_model::{AccountId, ErrorCode, MessageKind, MessageRow, MessageState};
use tempfile::TempDir;

const ME: &str = "1000001";

struct Sender {
    world: World,
    account: AccountId,
    folder: TempDir,
}

impl Sender {
    fn new() -> Self {
        let world = World::new();
        let account = world.sign_in(ME);
        world.open(account, &with(ANH));
        Self {
            world,
            account,
            folder: tempfile::tempdir().unwrap(),
        }
    }
    fn picture(&self, name: &str) -> PathBuf {
        let path = self.folder.path().join(name);
        image::RgbImage::from_pixel(30, 20, image::Rgb([200, 0, 0]))
            .save(&path)
            .unwrap();
        path
    }
    fn file(&self, name: &str, size: usize) -> PathBuf {
        let path = self.folder.path().join(name);
        fs::write(&path, vec![7; size]).unwrap();
        path
    }
    fn send(&self, paths: &[&PathBuf], words: &str) -> Result<(), ErrorCode> {
        let paths = paths.iter().map(|path| (*path).clone()).collect();
        let engine = self.world.engine();
        self.world
            .answer(engine.send_files(&self.account, &with(ANH), paths, words.into()))
    }
    fn rows(&self) -> Arc<Vec<MessageRow>> {
        self.world
            .engine()
            .message_window(&self.account, &with(ANH))
    }
    fn wait_all(&self, state: MessageState) {
        wait("the result", || {
            self.rows().iter().all(|row| row.state == state)
        });
    }
    fn count(&self, path: &str) -> usize {
        self.world
            .server
            .requests()
            .iter()
            .filter(|r| r.path == path)
            .count()
    }
}

#[test]
fn a_picture_is_shown_at_once_and_arrives_whole() {
    let s = Sender::new();
    s.world
        .server
        .delay_replies(ME, std::time::Duration::from_millis(300));
    let path = s.picture("biển.png");
    s.send(&[&path], "  Đẹp không? ").unwrap();
    let row = s.rows()[0].clone();
    assert_eq!(
        (row.kind, &*row.body, row.state),
        (MessageKind::Photo, "Đẹp không?", MessageState::Sending)
    );
    let picture = row.attachment.unwrap();
    assert_eq!(
        (picture.width, picture.height, &*picture.album),
        (30, 20, "")
    );
    let preview = s
        .world
        .engine()
        .load_picture(&s.account, &picture.url, Frame::default());
    s.world.answer(preview).unwrap();
    assert!(
        s.world.engine().take_picture(preview).is_some(),
        "from this machine"
    );
    s.wait_all(MessageState::Sent);
    let rows = s.rows();
    assert_eq!(rows.len(), 1, "the echo is not a second message");
    let url = rows[0].attachment.clone().unwrap().url;
    assert!(url.starts_with("http"), "{url}");
    let saved = s
        .world
        .engine()
        .save_file(&s.account, &url, s.folder.path(), "lại.png");
    s.world.answer(saved).unwrap();
    let saved = s.world.engine().take_path(saved).unwrap();
    assert_eq!(fs::read(saved).unwrap(), fs::read(path).unwrap());
}

#[test]
fn several_pictures_are_an_album_and_the_words_follow() {
    let s = Sender::new();
    let paths = [s.picture("a.png"), s.file("b.txt", 10), s.picture("c.png")];
    s.send(&[&paths[0], &paths[1], &paths[2]], "đây nhé")
        .unwrap();
    s.wait_all(MessageState::Sent);
    let rows = s.rows();
    let kinds: Vec<_> = rows.iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            MessageKind::Photo,
            MessageKind::File,
            MessageKind::Photo,
            MessageKind::Text
        ]
    );
    assert_eq!(bodies(&rows), ["", "b.txt", "", "đây nhé"]);
    let album = |n: usize| rows[n].attachment.clone().unwrap();
    assert!(!album(0).album.is_empty() && album(0).album == album(2).album);
    assert_eq!(
        (
            album(0).album_place,
            album(2).album_place,
            album(2).album_count
        ),
        (0, 1, 2)
    );
    // In this order at the server as well.
    let requests = s.world.server.requests();
    let sent: Vec<_> = requests
        .iter()
        .filter(|r| {
            r.path.ends_with("/send") || r.path.ends_with("/msg") || r.path.ends_with("/sms")
        })
        .collect();
    assert!(sent.last().unwrap().path.ends_with("/sms"));
}

#[test]
fn text_overtakes_a_file_that_is_not_ready() {
    let s = Sender::new();
    s.world.server.hold_files(ME, true);
    let path = s.file("lớn.zip", 5_000_000);
    s.send(&[&path], "").unwrap();
    let engine = s.world.engine();
    let id = s.rows()[0].local_id;
    wait("the upload", || {
        engine.sending_progress(&s.account, id) == Some((5_000_000, 5_000_000))
    });
    s.world
        .answer(engine.send_text(&s.account, &with(ANH), "đang gửi tệp".into(), None, vec![]))
        .unwrap();
    // The server's clock decides about the order, so they are told apart by what they say.
    let state = |body: &str| s.rows().iter().find(|row| row.body == body).unwrap().state;
    wait("the text", || state("đang gửi tệp") == MessageState::Sent);
    assert_eq!(state("lớn.zip"), MessageState::Sending);
    s.world.server.hold_files(ME, false);
    s.wait_all(MessageState::Sent);
    assert_eq!(engine.sending_progress(&s.account, id), None);
}

#[test]
fn a_failed_upload_can_be_tried_again() {
    let s = Sender::new();
    let path = s.file("a.txt", 10);
    s.world.server.refuse_messages(ME, Some(1));
    s.send(&[&path], "").unwrap();
    s.wait_all(MessageState::Failed);
    s.world.server.refuse_messages(ME, None);
    let id = s.rows()[0].local_id;
    s.world
        .answer(s.world.engine().retry_send(&s.account, id))
        .unwrap();
    s.wait_all(MessageState::Sent);
    assert_eq!(
        (s.rows().len(), s.count("/api/message/asyncfile/msg")),
        (1, 1)
    );
}

#[test]
fn a_film_goes_with_its_first_picture() {
    let s = Sender::new();
    let film = s.folder.path().join("biển.MP4");
    fs::write(&film, include_bytes!("../../im-codec/tests/data/film.mp4")).unwrap();
    s.send(&[&film], "Sóng").unwrap();
    s.wait_all(MessageState::Sent);
    let row = s.rows()[0].clone();
    assert_eq!((row.kind, &*row.body), (MessageKind::Video, "Sóng"));
    let shown = row.attachment.unwrap();
    assert_eq!((shown.width, shown.height), (160, 90));
    assert!((1_990..=2_100).contains(&shown.duration_ms));
    assert!(shown.url.starts_with("http") && shown.thumb.starts_with("http"));
    assert_ne!(shown.url, shown.thumb);
    let asked = s.world.server.requests();
    let sent = asked.into_iter().find(|r| r.path == "/api/message/forward");
    let sent = sent.unwrap().body;
    let info: serde_json::Value = serde_json::from_str(sent["msgInfo"].as_str().unwrap()).unwrap();
    assert_eq!(
        (&sent["msgType"], &info["title"]),
        (&5.into(), &"Sóng".into())
    );
    assert_eq!(
        (&info["videoUrl"], &info["thumbUrl"]),
        (&shown.url.into(), &shown.thumb.into())
    );

    // What only calls itself a film is a file.
    let other = s.file("x.mp4", 50);
    s.send(&[&other], "").unwrap();
    s.wait_all(MessageState::Sent);
    assert_eq!(s.rows().last().unwrap().kind, MessageKind::File);
}

#[test]
fn a_cancelled_upload_reaches_nobody() {
    let s = Sender::new();
    s.world.server.hold_files(ME, true);
    let (one, two) = (s.file("a.txt", 10), s.file("b.txt", 10));
    s.send(&[&one, &two], "").unwrap();
    // The second one is still waiting for its turn.
    for row in s.rows().iter() {
        s.world.engine().cancel_sending(&s.account, row.local_id);
    }
    s.wait_all(MessageState::Failed);
    assert_eq!(s.count("/api/message/asyncfile/msg"), 0);
}

#[test]
fn an_interrupted_upload_has_certainly_failed() {
    let mut s = Sender::new();
    s.world.server.hold_files(ME, true);
    let path = s.file("a.txt", 10);
    s.send(&[&path], "").unwrap();
    wait("the upload", || {
        s.count("/api/message/asyncfile/upload") == 1
    });
    s.world.restart();
    s.world.wait_status(s.account, AccountStatus::Online);
    let rows = s.world.open(s.account, &with(ANH));
    assert_eq!(rows[0].state, MessageState::Failed);
}

#[test]
fn what_cannot_be_sent_is_refused_as_a_whole() {
    let s = Sender::new();
    let (good, empty) = (s.file("a.txt", 10), s.file("trống.txt", 0));
    assert_eq!(s.send(&[&good, &empty], ""), Err(ErrorCode::Rejected));
    assert_eq!(
        s.send(&[&s.folder.path().join("không có")], ""),
        Err(ErrorCode::NotFound)
    );
    assert_eq!(s.send(&[], "lời"), Err(ErrorCode::Rejected));
    assert!(s.rows().is_empty());
    // It was there when it was chosen, but not any more when its turn came.
    s.world.server.refuse_messages(ME, Some(1));
    s.send(&[&good], "").unwrap();
    s.wait_all(MessageState::Failed);
    fs::remove_file(good).unwrap();
    s.world.server.refuse_messages(ME, None);
    let id = s.rows()[0].local_id;
    s.world
        .answer(s.world.engine().retry_send(&s.account, id))
        .unwrap();
    s.wait_all(MessageState::Failed);
}

#[test]
fn a_path_from_here_is_as_good_as_a_whole_one() {
    let s = Sender::new();
    let path = PathBuf::from("Cargo.toml");
    assert!(path.is_relative() && path.exists());
    s.send(&[&path], "").unwrap();
    s.wait_all(MessageState::Sent);
    assert_eq!(bodies(&s.rows()), ["Cargo.toml"]);
}
