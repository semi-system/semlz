//! Calls, with a relay and somebody at the other end who says back whatever is said.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use im_call::{picture, relay, rtcp, rtp};
use serde_json::{Value, json};
use tokio::net::UdpSocket;

use crate::{TestServer, User};

const TOKEN: u32 = 0x5EC2_E700;
const SESSION: &str = "a session that both show to the relay";
/// Addresses of nobody. The engine is told where the relay really is.
const RELAYS: [&str; 2] = ["203.0.113.1:4200", "203.0.113.2:4200"];

/// What the relay has seen, and how it behaves.
#[derive(Default)]
pub struct FakeRelay {
    address: Mutex<Option<SocketAddr>>,
    /// Lets nobody in.
    pub refuses: AtomicBool,
    /// Nobody speaks at the other end, as if their connection were gone.
    pub is_silent: AtomicBool,
    pub registered: AtomicU32,
    pub sounds: AtomicU32,
    pub reports: AtomicU32,
    /// Those that tell which packets have come.
    pub acknowledged: AtomicU32,
    pub left: AtomicU32,
    /// What the camera at the other end shows, again and again. The first of them stands by itself.
    pub camera: Mutex<Vec<Vec<u8>>>,
    /// The next packet of a picture gets lost.
    pub loses: AtomicBool,
    /// How often a whole picture was asked for, and reports about pictures.
    pub wholes: AtomicU32,
    pub picture_reports: AtomicU32,
    /// The pictures of the user, put together, and what was said about their camera last.
    pub seen: Mutex<Vec<picture::Picture>>,
    pub camera_is_on: AtomicBool,
    /// Asks for a whole picture with the next packet of sound.
    pub wants_whole: AtomicBool,
    /// The user has come into a room, where two others say back whatever is said.
    pub is_room: AtomicBool,
    /// The short id that the user has there.
    us: AtomicU32,
    /// Whose picture the user wants there, and in which size. 22 has two, and shows what [`Self::camera`] has.
    pub wanted: Mutex<Vec<(u32, u8)>>,
    /// How often the user has told in which sizes there is a picture of them.
    pub offered: AtomicU32,
    /// What the relay sends next, before anything else.
    says: Mutex<Vec<Vec<u8>>>,
    eyes: Mutex<picture::Assembler>,
    film: Mutex<Option<Roll>>,
}

/// How far the camera has got.
struct Roll {
    counter: rtp::Sender,
    sender: picture::Sender,
    next: usize,
    time: u32,
}

impl FakeRelay {
    /// Said before anybody can ask for it, which may be sooner than [`Self::run`] gets its turn.
    pub(crate) fn is_at(&self, address: SocketAddr) {
        *self.address.lock().unwrap() = Some(address);
    }

    pub(crate) async fn run(self: Arc<Self>, socket: UdpSocket) {
        let mut buffer = [0; 2048];
        loop {
            // Windows tells here that something sent before could not be delivered.
            let Ok((length, from)) = socket.recv_from(&mut buffer).await else {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                continue;
            };
            let answer = self.answer(&buffer[..length]);
            let is_sound = answer.as_ref().is_some_and(|answer| answer[0] == 4);
            let mut pictures = if is_sound { self.film() } else { Vec::new() };
            if is_sound && self.wants_whole.swap(false, Ordering::SeqCst) {
                // About the source of the sound that has just come.
                let us = u32::from_be_bytes(buffer[13..17].try_into().unwrap());
                pictures.push([&[0x0F][..], &rtcp::ask_for_whole(6, us)].concat());
            }
            let mut answers: Vec<_> = answer.into_iter().chain(pictures).collect();
            if is_sound && self.is_room.load(Ordering::SeqCst) {
                // Everybody has a source of their own.
                let mut another = answers[0].clone();
                answers[0][9..13].copy_from_slice(&[0, 0, 0, 22]);
                another[9..13].copy_from_slice(&[0, 0, 0, 33]);
                answers.push(another);
                if !self.camera.lock().unwrap().is_empty() {
                    answers.push(two_sizes());
                }
            }
            answers.append(&mut self.says.lock().unwrap());
            for packet in answers {
                let _ = socket.send_to(&packet, from).await;
            }
        }
    }

    /// Tells who is in the room: with the next packet that comes from there.
    pub fn tell_room(&self, us: u32, people: &[u32]) {
        let people: Vec<u8> = people.iter().flat_map(|id| id.to_le_bytes()).collect();
        self.say(us, 50, 0, &people);
    }

    /// Why is 0 for somebody who went, 1 for the end of the call, 2 for somebody who was put out.
    pub fn tell_left(&self, who: u32, why: u8) {
        self.say(who, 3, why, &[]);
    }

    fn say(&self, about: u32, command: u8, part: u8, body: &[u8]) {
        let mut packet = vec![2, 1, 0, 0, 0, 0, 0, 0, 0, 0];
        packet.extend(about.to_le_bytes());
        packet.extend([0, 0, 0, 0, command, 0, part]);
        packet.extend(body);
        self.says.lock().unwrap().push(packet);
    }

    /// A picture with every third packet of sound.
    fn film(&self) -> Vec<Vec<u8>> {
        let is_room = self.is_room.load(Ordering::SeqCst);
        let wanted = self.wanted.lock().unwrap().clone();
        if is_room
            && !wanted
                .iter()
                .any(|(who, quality)| *who == 22 && *quality != relay::NONE)
        {
            return Vec::new();
        }
        let camera = self.camera.lock().unwrap();
        if camera.is_empty() || !self.sounds.load(Ordering::SeqCst).is_multiple_of(3) {
            return Vec::new();
        }
        let mut film = self.film.lock().unwrap();
        let roll = film.get_or_insert_with(|| Roll {
            counter: rtp::Sender::new(5, 0, 0),
            sender: if is_room {
                picture::Sender::new(22, 65_530).for_room()
            } else {
                picture::Sender::new(6, 65_530)
            },
            next: 0,
            time: 0,
        });
        let is_whole = roll.next == 0;
        let picture = &camera[roll.next];
        roll.next = (roll.next + 1) % camera.len();
        roll.time += 5400;
        let packets = roll
            .sender
            .next(&mut roll.counter, picture, is_whole, roll.time);
        let kept = packets
            .into_iter()
            .filter(|_| !self.loses.swap(false, Ordering::SeqCst));
        kept.map(|packet| [&[0x0E][..], &packet].concat()).collect()
    }

    fn answer(&self, packet: &[u8]) -> Option<Vec<u8>> {
        let count = |counter: &AtomicU32| counter.fetch_add(1, Ordering::SeqCst);
        match packet {
            [1, 0x7E, ..] if packet[18] == 3 => {
                assert_eq!(packet[20], 0, "the others go on");
                count(&self.left);
                None
            }
            [1, 0x7E, ..] => {
                let us = u32::from_le_bytes(packet[10..14].try_into().unwrap());
                self.us.store(us, Ordering::SeqCst);
                self.wanted.lock().unwrap().clear();
                assert!(packet.ends_with(SESSION.as_bytes()), "without the session");
                count(&self.registered);
                self.is_room.store(packet[20] == 4, Ordering::SeqCst);
                let refuses = self.refuses.load(Ordering::SeqCst);
                let mut answer = [&[2, 0x7E][..], &packet[2..21]].concat();
                answer.extend((if refuses { -106_i32 } else { 0 }).to_le_bytes());
                answer.extend(&packet[21..25]);
                answer.extend(TOKEN.to_le_bytes());
                answer.extend([14, 0]);
                answer.extend(b"198.51.100.7|9");
                Some(answer)
            }
            [1, 1, ..] if packet[18] == 5 => Some(packet.to_vec()),
            [1, 1, ..] => {
                match (packet[18], packet[20]) {
                    (32, 9) => {
                        count(&self.left);
                    }
                    (32, 12) => {
                        count(&self.offered);
                    }
                    (32, 13) => {
                        let (list, _) = packet[24..].as_chunks::<5>();
                        let read = |[a, b, c, d, quality]: &[u8; 5]| {
                            (u32::from_le_bytes([*a, *b, *c, *d]), *quality)
                        };
                        *self.wanted.lock().unwrap() = list.iter().map(read).collect();
                    }
                    (32, part @ (7 | 8)) => self.camera_is_on.store(part == 7, Ordering::SeqCst),
                    _ => {}
                }
                None
            }
            [0x0D, _, _, _, _, inner @ ..] => {
                let mut eyes = self.eyes.lock().unwrap();
                let packet = rtp::read(inner).expect("a picture");
                if self.is_room.load(Ordering::SeqCst) {
                    let sequence = packet.mark.map(|mark| mark.sequence);
                    assert_eq!(sequence, Some(packet.sequence), "marked for the relay");
                    assert_eq!(packet.source, self.us.load(Ordering::SeqCst));
                }
                eyes.put(&packet, 0);
                self.seen.lock().unwrap().extend(eyes.next(0));
                None
            }
            [0x0F, _, _, _, _, _, kind, ..] => {
                count(&self.picture_reports);
                if *kind == 206 {
                    count(&self.wholes);
                    if let Some(roll) = &mut *self.film.lock().unwrap() {
                        roll.next = 0;
                    }
                }
                None
            }
            [kind @ (3 | 5), a, b, c, d, inner @ ..] => {
                assert_eq!(
                    u32::from_le_bytes([*a, *b, *c, *d]),
                    TOKEN,
                    "with the token of the relay"
                );
                if *kind == 3 && self.is_room.load(Ordering::SeqCst) {
                    let source = rtp::read(inner).map(|packet| packet.source);
                    let us = self.us.load(Ordering::SeqCst);
                    assert_eq!(source, Some(us), "or nobody knows who speaks");
                }
                if *kind == 5 && inner[1] == 205 && inner[0] & 0x1F == 15 {
                    count(&self.acknowledged);
                    return None;
                }
                count(if *kind == 3 {
                    &self.sounds
                } else {
                    &self.reports
                });
                let is_silent = self.is_silent.load(Ordering::SeqCst);
                (*kind == 3 && !is_silent).then(|| [&[4][..], inner].concat())
            }
            _ => None,
        }
    }
}

/// As 22 tells the others in a room.
fn two_sizes() -> Vec<u8> {
    let of = relay::Parties {
        us: 22,
        them: 0,
        call: 0,
        session: "",
        we_called: true,
        is_room: true,
    };
    let size = |id: u8| relay::Quality {
        id,
        kbit: 300,
        width: 320 * u16::from(id),
        height: 180 * u16::from(id),
    };
    relay::offer(&of, 0, 1, &[size(1), size(2)])
}

pub(crate) fn answer(user: &mut User, path: &str, body: &Value) -> Option<Value> {
    let data = match path {
        "/api/voicecall/requestcall" => {
            let servers =
                RELAYS.map(|address| json!({"rtpaddr": address, "rtcpaddr": address, "tpType": 0}));
            json!({"status": if user.refuses_calls { 4 } else { 0 }, "id": 4711, "fromId": 11, "toId": 22,
                "sessId": SESSION, "servers": servers})
        }
        "/api/voicecall/group/requestcall" => {
            let servers =
                RELAYS.map(|address| json!({"rtpaddr": address, "rtcpaddr": address, "tpType": 0}));
            // Whoever is asked gets 22, 33 and so on for a short id.
            let people: Vec<String> = serde_json::from_str(body["partners"].as_str()?).ok()?;
            let names = people.iter().enumerate();
            let names = names.map(|(n, person)| ((22 + 11 * n).to_string(), json!(person)));
            json!({"status": if user.refuses_calls { 4 } else { 0 }, "callId": 4711, "hostCall": 11, "groupId": 900,
                "callSetting": {"session": SESSION, "servers": servers}, "noise": Value::from_iter(names)})
        }
        "/api/voicecall/group/adduser" => {
            // Those who are no friends of the group are not let in.
            let people: Vec<String> = serde_json::from_str(body["partners"].as_str()?).ok()?;
            let names = people.iter().zip(44..);
            let names = names.map(|(person, id)| (id.to_string(), json!(person)));
            json!({"status": i32::from(user.refuses_calls), "params": {"noise": Value::from_iter(names)}})
        }
        "/api/voicecall/group/request" => {
            user.tell_of_call(
                "group_ring_ring",
                &json!({"id": body["callId"], "fromId": 22}),
            );
            json!({"status": 0})
        }
        "/api/voicecall/request" => {
            user.tell_of_call("ring_ring", &json!({"callId": body["callId"]}));
            json!({"status": 0})
        }
        path if path.starts_with("/api/voicecall/") => json!({}),
        _ => return None,
    };
    Some(json!({"error_code": 0, "data": data}))
}

impl User {
    fn tell_of_call(&mut self, act: &str, data: &Value) {
        let content = json!({"act_type": "voip", "act": act, "data": data.to_string()});
        self.tell(601, &json!({"controls": [{"content": content}]}));
    }
}

impl TestServer {
    pub fn relay(&self) -> &FakeRelay {
        &self.shared.relay
    }

    /// Where the relay really is.
    pub fn relay_address(&self) -> Option<SocketAddr> {
        *self.shared.relay.address.lock().unwrap()
    }

    /// The service does not let this user call anybody.
    pub fn refuse_calls(&self, uid: &str) {
        self.shared.lock().users.get_mut(uid).unwrap().refuses_calls = true;
    }

    /// Somebody calls the user.
    pub fn call(&self, uid: &str, from: &str, call: u32) {
        self.let_call(uid, from, call, false);
    }

    /// Somebody calls the user and shows their picture.
    pub fn call_with_picture(&self, uid: &str, from: &str, call: u32) {
        self.let_call(uid, from, call, true);
    }

    /// Somebody calls a group. The short ids are 11 for the user, 22 for whoever calls and 33 for a third.
    pub fn call_group(&self, uid: &str, group: &str, [from, third]: [&str; 2], call: u32) {
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
        let servers =
            RELAYS.map(|address| json!({"rtpaddr": address, "rtcpaddr": address, "tpType": 0}));
        let data = json!({"id": call, "fromId": 22, "receiverId": 11, "hostCall": 22, "groupId": 900,
            "groupNoiseId": group, "callType": 0, "interval": 2, "ts": u64::try_from(now).unwrap(),
            "callSetting": {"session": SESSION, "servers": servers},
            "partnerInfo": [{"userId": 22, "audioState": 0, "videoState": 1, "callState": 7},
                {"userId": 33, "audioState": 0, "videoState": 1, "callState": 1}],
            "mapNoiseId": {"22": from, "33": third}});
        self.tell_of_call(uid, "group_request", &data);
    }

    fn let_call(&self, uid: &str, from: &str, call: u32, is_video: bool) {
        let params = json!({"sessId": SESSION, "rtpIP": RELAYS[1], "rtcpIP": RELAYS[1],
            "extendData": json!({"serverAddr": [{"rtp": RELAYS[0], "rtcp": RELAYS[0]}], "callType": i32::from(is_video)}).to_string()});
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
        let data = json!({"callId": call, "uidN": from, "uidFrom": 22, "uidTo": 11,
            "ts": u64::try_from(now).unwrap(), "params": params.to_string()});
        self.tell_of_call(uid, "request", &data);
    }

    /// What the other side does, or another device of the user: as `act` of a call.
    pub fn tell_of_call(&self, uid: &str, act: &str, data: &Value) {
        self.shared
            .lock()
            .users
            .get_mut(uid)
            .unwrap()
            .tell_of_call(act, data);
    }
}
