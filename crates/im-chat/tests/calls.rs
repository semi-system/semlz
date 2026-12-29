mod common;

use std::net::SocketAddr;

use common::{Answer, client, start};
use im_chat::{
    CallNews, Invitation, Meeting, Reach, Relay, accept_call, ask_for_call, confirm_call,
    decline_call, give_up_call, hang_up_call, invite, parse_calls, tell_ringing,
};
use im_model::ErrorCode;
use serde_json::{Value, json};

const ASK: &str = "/api/voicecall/requestcall";
const INVITE: &str = "/api/voicecall/request";
const ANSWER: &str = "/api/voicecall/answer";
const NOW: i64 = 1_766_700_000_000;

fn relay(address: &str) -> Relay {
    let sound: SocketAddr = address.parse().unwrap();
    Relay {
        sound,
        reports: sound,
        kind: 0,
    }
}

fn meeting() -> Meeting {
    Meeting {
        call: 77,
        us: 11,
        them: 22,
        session: "bi-mat".into(),
        relays: vec![relay("171.244.0.1:4200"), relay("171.244.0.2:4200")],
    }
}

fn news(act: &str, data: &Value) -> Option<CallNews> {
    let content = json!({"act_type": "voip", "act": act, "data": data.to_string()});
    let data = json!({"controls": [{"content": content}]});
    parse_calls(&data, "1000001", NOW).pop()
}

/// As it comes, with the caller's part written as a text inside of a text.
fn invitation(change: impl Fn(&mut Value, &mut Value)) -> Option<CallNews> {
    let mut params = json!({"sessId": "bi-mat", "rtpIP": "171.244.0.2:4200", "rtcpIP": "171.244.0.2:4201",
        "extendData": json!({"callType": 0, "serverAddr": [
            {"rtp": "171.244.0.1:4200", "rtcp": "171.244.0.1:4200", "tpType": 1},
            {"rtp": "171.244.0.2:4200", "rtcp": "171.244.0.2:4201"}]}).to_string()});
    let mut data =
        json!({"callId": 77, "uidN": "1000002", "uidFrom": 22, "uidTo": 11, "ts": NOW - 2000});
    change(&mut data, &mut params);
    data["params"] = json!(params.to_string());
    news("request", &data)
}

#[tokio::test]
async fn a_call_is_asked_for_and_then_rings() {
    let (fake, session) = start().await;
    let answer = json!({"status": 0, "id": 77, "fromId": 11, "toId": "22", "sessId": "bi-mat", "servers": [
        {"rtpaddr": "171.244.0.1:4200", "rtcpaddr": "171.244.0.1:4200", "tpType": 0},
        {"rtpaddr": "171.244.0.2:4200", "rtcpaddr": "171.244.0.2:4200"}, {"rtpaddr": ""}]});
    fake.answer(ASK, Answer::Data(answer));
    fake.answer(INVITE, Answer::Data(json!("")));
    let asked = ask_for_call(&client(), &session, "1000002", 5, false).await;
    assert_eq!(asked, Ok(meeting()));
    let sent = &fake.bodies(ASK)[0];
    assert_eq!(
        (&sent["calleeId"], &sent["callId"], &sent["typeRequest"]),
        (&json!("1000002"), &json!(5), &json!(1))
    );

    let reached = [Reach { answers: 14, ms: 9 }, Reach::default()];
    let chosen = relay("171.244.0.1:4200");
    invite(
        &client(),
        &session,
        "1000002",
        &meeting(),
        chosen,
        &reached,
        false,
    )
    .await
    .unwrap();
    let sent = &fake.bodies(INVITE)[0];
    assert_eq!(
        (&sent["callId"], &sent["session"], &sent["rtpAddress"]),
        (&json!(77), &json!("bi-mat"), &json!("171.244.0.1:4200"))
    );
    let codec: Value = serde_json::from_str(sent["codec"].as_str().unwrap()).unwrap();
    assert_eq!(codec[0]["payload"], 112);
    let abilities: Value = serde_json::from_str(sent["extendData"].as_str().unwrap()).unwrap();
    assert_eq!(abilities["p2p"], json!([]), "nobody learns our address");
    assert_eq!(abilities["serverResult"][0]["recv"], 14);
    assert_eq!(abilities["serverAddr"][1]["rtp"], "171.244.0.2:4200");
}

#[tokio::test]
async fn a_call_may_be_refused_before_it_rings() {
    let (fake, session) = start().await;
    for answer in [
        json!({"status": 4, "msg": "x"}),
        json!({"status": 0, "id": 77, "fromId": 11, "toId": 22, "sessId": "a", "servers": []}),
    ] {
        fake.answer(ASK, Answer::Data(answer));
        assert!(
            ask_for_call(&client(), &session, "1", 5, false)
                .await
                .is_err()
        );
    }
    fake.answer(ASK, Answer::Error(114));
    let asked = ask_for_call(&client(), &session, "1", 5, false).await;
    assert_eq!(asked, Err(ErrorCode::Rejected));
}

#[tokio::test]
async fn whoever_is_called_answers_or_not() {
    let (fake, session) = start().await;
    for path in ["ringring", "answer", "answerack", "cancel", "endcall"] {
        let path = format!("/api/voicecall/{path}");
        fake.answer(&path, Answer::Data(json!({})));
    }
    let (http, session) = (client(), session);
    let invitation = Invitation {
        caller: "1000002".into(),
        is_video: false,
        meeting: meeting(),
        room: None,
    };
    tell_ringing(&http, &session, "1000002", 77).await.unwrap();
    let chosen = relay("171.244.0.2:4200");
    accept_call(&http, &session, &invitation, chosen)
        .await
        .unwrap();
    decline_call(&http, &session, &invitation, false)
        .await
        .unwrap();
    decline_call(&http, &session, &invitation, true)
        .await
        .unwrap();
    let sent = fake.bodies(ANSWER);
    assert_eq!(
        (&sent[0]["status"], &sent[1]["status"], &sent[2]["status"]),
        (&json!(0), &json!(3), &json!(1))
    );
    assert_eq!(sent[0]["session_id"], "bi-mat");
    let abilities: Value = serde_json::from_str(sent[0]["extendData"].as_str().unwrap()).unwrap();
    assert_eq!(abilities["p2p"], json!([]));
    assert_eq!(abilities["serverAddr"][0]["rtp"], "171.244.0.2:4200");

    confirm_call(&http, &session, "1000002", 77).await.unwrap();
    give_up_call(&http, &session, "1000002", 77).await.unwrap();
    hang_up_call(&http, &session, "1000002", 77).await.unwrap();
    let who = |path: &str, field: &str| fake.bodies(path)[0][field].clone();
    assert_eq!(who("/api/voicecall/ringring", "callerId"), "1000002");
    assert_eq!(who("/api/voicecall/answerack", "calleeId"), "1000002");
    assert_eq!(who("/api/voicecall/cancel", "callerId"), "1000002");
    assert_eq!(who("/api/voicecall/endcall", "uidTo"), "1000002");
}

#[test]
fn an_invitation_names_the_caller_and_the_relays() {
    let Some(CallNews::Invited(invited)) = invitation(|_, _| {}) else {
        panic!("no invitation");
    };
    assert_eq!((&*invited.caller, invited.is_video), ("1000002", false));
    let Meeting {
        call,
        us,
        them,
        session,
        relays,
    } = invited.meeting;
    assert_eq!((call, us, them, &*session), (77, 11, 22, "bi-mat"));
    let addresses: Vec<_> = relays.iter().map(|r| r.sound.to_string()).collect();
    assert_eq!(addresses, ["171.244.0.2:4200", "171.244.0.1:4200"]);
    assert_eq!(relays[0].reports.port(), 4201);
    assert_eq!(relays[1].kind, 1);
}

#[test]
fn what_does_not_concern_us_does_not_ring() {
    let rings = |change: fn(&mut Value, &mut Value)| invitation(change).is_some();
    assert!(rings(|data, _| data["ts"] = json!((NOW / 1000).to_string())));
    assert!(
        !rings(|data, _| data["ts"] = json!(NOW - 120_000)),
        "long over"
    );
    assert!(
        !rings(|data, _| data["uidN"] = json!("1000001")),
        "we call on the phone"
    );
    assert!(!rings(|data, _| data["uidN"] = Value::Null));
    assert!(!rings(|_, params| params["sessId"] = json!("")));
    assert_eq!(news("group_request", &json!({"callId": 77})), None);
    assert_eq!(news("answer", &json!({"callId": 77, "status": 5})), None);
    assert_eq!(news("answer", &json!({"status": 0})), None);
}

/// They come from whoever calls, who could be anybody.
#[test]
fn nobody_makes_us_talk_to_a_device_at_home() {
    for address in [
        "192.168.1.1:80",
        "10.0.0.1:53",
        "127.0.0.1:4200",
        "172.16.0.9:1",
        "169.254.1.1:1",
        "0.0.0.0:1",
        "100.64.0.1:1",
        "224.0.0.1:1",
        "255.255.255.255:1",
        "[::1]:80",
        "171.244.0.1:0",
        "example.com:80",
    ] {
        let invited = invitation(|_, params| {
            *params = json!({"sessId": "a", "rtpIP": address,
                "extendData": json!({"serverAddr": [{"rtp": address}]}).to_string()});
        });
        let Some(CallNews::Invited(invited)) = invited else {
            panic!("no invitation");
        };
        assert_eq!(invited.meeting.relays, [], "{address}");
    }
}

#[test]
fn a_call_goes_on_and_ends() {
    let call = |act: &str| news(act, &json!({"callId": "77"}));
    assert_eq!(call("ring_ring"), Some(CallNews::Rings(77)));
    assert_eq!(call("cancel"), Some(CallNews::Over(77)));
    assert_eq!(call("end_call"), Some(CallNews::Over(77)));
    let params = json!({"rtpSerIp": "171.244.0.2:4200"}).to_string();
    let picked_up = news(
        "answer",
        &json!({"callId": 77, "status": 0, "params": params}),
    );
    let relay = Some("171.244.0.2:4200".parse().unwrap());
    assert_eq!(picked_up, Some(CallNews::Accepted { call: 77, relay }));
    let declined = news("answer", &json!({"callId": 77, "status": 3}));
    assert_eq!(
        declined,
        Some(CallNews::Refused {
            call: 77,
            busy: false
        })
    );
}

#[test]
fn secrets_stay_out_of_the_log() {
    let shown = format!("{:?}", invitation(|_, _| {}));
    assert!(
        !shown.contains("bi-mat") && !shown.contains("171.244"),
        "{shown}"
    );
}
