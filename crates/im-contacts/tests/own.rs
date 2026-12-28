mod common;

use common::{Answer, client, start};
use im_contacts::{OwnChange, OwnPicture, change_me, me, my_pictures};
use im_model::{ErrorCode, Gender};
use serde_json::{Value, json};

const ME: &str = "/api/social/profile/me-v2";
const UPDATE: &str = "/api/social/profile/update";
const STATUS: &str = "/api/social/profile/status";

fn about(package: i64) -> Answer {
    Answer::Data(
        json!({"profile": {"userId": "1000001", "displayName": "An", "zaloName": "An", "sdob": "01/02/1990",
        "gender": 0, "status": "Chào", "bizPkg": {"label": null, "pkgId": package}}}),
    )
}

fn named(name: &str, birthday: &str) -> OwnChange {
    OwnChange::Who {
        name: name.into(),
        birthday: birthday.into(),
        gender: Gender::Female,
    }
}

#[tokio::test]
async fn our_own_profile_is_read() {
    let (fake, session) = start().await;
    fake.answer(ME, about(0));
    let person = me(&client(), &session).await.unwrap();
    assert_eq!(
        (
            &*person.id,
            &*person.own_name,
            &*person.birthday,
            &*person.about
        ),
        ("1000001", "An", "01/02/1990", "Chào")
    );
    assert_eq!(person.gender, Gender::Male);
}

#[tokio::test]
async fn name_birthday_and_gender_go_together() {
    let (fake, session) = start().await;
    fake.answer(ME, about(0));
    fake.answer(UPDATE, Answer::Data(json!("")));
    change_me(&client(), &session, 7, &named("  An Nguyễn ", "29/02/2000"))
        .await
        .unwrap();
    let sent = &fake.bodies(UPDATE)[0];
    let profile: Value = serde_json::from_str(sent["profile"].as_str().unwrap()).unwrap();
    assert_eq!(
        profile,
        json!({"name": "An Nguyễn", "dob": "2000-02-29", "gender": 1})
    );
    assert_eq!(
        (&sent["biz"], &sent["language"]),
        (&json!("{}"), &json!("vi"))
    );
}

#[tokio::test]
async fn earlier_pictures_are_listed_taken_again_and_deleted() {
    let (fake, session) = start().await;
    let photo = |id: &str| json!({"photoId": id, "bkUrl": format!("https://x/{id}.jpg"), "url": "https://x/x.jxl"});
    let list = json!({"albumId": "0", "photos": [photo("8"), photo("7"), {"photoId": "6"}]});
    fake.answer("/api/social/avatar-list", Answer::Data(list));
    let picture = |id: &str| OwnPicture {
        id: id.into(),
        url: format!("https://x/{id}.jpg"),
    };
    assert_eq!(
        my_pictures(&client(), &session).await.unwrap(),
        [picture("8"), picture("7")]
    );

    let (again, forget) = ("/api/social/reuse-avatar", "/api/social/del-avatars");
    fake.answer(again, Answer::Data(Value::Null));
    let change = OwnChange::PictureAgain("7".into());
    change_me(&client(), &session, 1, &change).await.unwrap();
    assert_eq!(
        fake.bodies(again),
        [json!({"photoId": "7", "isPostSocial": 0, "imei": "device-0001"})]
    );
    let change = OwnChange::ForgetPicture("8".into());
    fake.answer(
        forget,
        Answer::Data(json!({"delPhotoIds": ["8"], "errMap": {}})),
    );
    change_me(&client(), &session, 2, &change).await.unwrap();
    assert_eq!(
        fake.bodies(forget),
        [json!({"delPhotos": "[{\"photoId\":\"8\"}]", "imei": "device-0001"})]
    );
    // The answer can be a yes and still name nothing that is gone.
    fake.answer(
        forget,
        Answer::Data(json!({"delPhotoIds": [], "errMap": {"8": 1}})),
    );
    let kept = change_me(&client(), &session, 3, &change).await;
    assert_eq!(kept, Err(ErrorCode::Rejected));
}

#[tokio::test]
async fn what_makes_no_sense_is_not_sent() {
    let (fake, session) = start().await;
    fake.answer(ME, about(0));
    fake.answer(UPDATE, Answer::Data(json!("")));
    let long = "a".repeat(41);
    for (name, birthday) in [
        ("", "01/02/1990"),
        (&*long, "01/02/1990"),
        ("An", ""),
        ("An", "29/02/2001"),
        ("An", "31/04/2000"),
        ("An", "1/13/2000"),
        ("An", "00/01/2000"),
        ("An", "01/02/90"),
        ("An", "+1/02/1990"),
    ] {
        let changed = change_me(&client(), &session, 7, &named(name, birthday)).await;
        assert_eq!(changed, Err(ErrorCode::Rejected), "{name} {birthday}");
    }
    assert!(fake.bodies(UPDATE).is_empty());
}

/// The server would forget what kind of business it is, which we do not know how to repeat.
#[tokio::test]
async fn the_profile_of_a_business_is_left_alone() {
    let (fake, session) = start().await;
    fake.answer(ME, about(1));
    fake.answer(UPDATE, Answer::Data(json!("")));
    let changed = change_me(&client(), &session, 7, &named("An", "01/02/1990")).await;
    assert_eq!(changed, Err(ErrorCode::Rejected));
    assert!(fake.bodies(UPDATE).is_empty());
}

#[tokio::test]
async fn a_few_words_about_us_may_also_be_none() {
    let (fake, session) = start().await;
    fake.answer(STATUS, Answer::Data(json!("")));
    for words in [" Đi vắng ", ""] {
        let change = OwnChange::About(words.into());
        change_me(&client(), &session, 7, &change).await.unwrap();
    }
    assert_eq!(
        fake.bodies(STATUS),
        [json!({"status": "Đi vắng"}), json!({"status": ""})]
    );
}
