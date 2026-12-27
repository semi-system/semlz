//! Calls, with a relay and somebody at the other end who says back whatever is said.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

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
    pub left: AtomicU32,
}

impl FakeRelay {
    pub(crate) async fn run(self: Arc<Self>, socket: UdpSocket) {
        *self.address.lock().unwrap() = socket.local_addr().ok();
        let mut buffer = [0; 2048];
        while let Ok((length, from)) = socket.recv_from(&mut buffer).await {
            if let Some(answer) = self.answer(&buffer[..length]) {
                let _ = socket.send_to(&answer, from).await;
            }
        }
    }

    fn answer(&self, packet: &[u8]) -> Option<Vec<u8>> {
        let count = |counter: &AtomicU32| counter.fetch_add(1, Ordering::SeqCst);
        match packet {
            [1, 0x7E, ..] => {
                assert!(packet.ends_with(SESSION.as_bytes()), "without the session");
                count(&self.registered);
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
                if packet[18] == 32 {
                    count(&self.left);
                }
                None
            }
            [kind @ (3 | 5), a, b, c, d, inner @ ..] => {
                assert_eq!(
                    u32::from_le_bytes([*a, *b, *c, *d]),
                    TOKEN,
                    "with the token of the relay"
                );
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

pub(crate) fn answer(user: &mut User, path: &str, body: &Value) -> Option<Value> {
    let data = match path {
        "/api/voicecall/requestcall" => {
            let servers =
                RELAYS.map(|address| json!({"rtpaddr": address, "rtcpaddr": address, "tpType": 0}));
            json!({"status": if user.refuses_calls { 4 } else { 0 }, "id": 4711, "fromId": 11, "toId": 22,
                "sessId": SESSION, "servers": servers})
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
        let params = json!({"sessId": SESSION, "rtpIP": RELAYS[1], "rtcpIP": RELAYS[1],
            "extendData": json!({"serverAddr": [{"rtp": RELAYS[0], "rtcp": RELAYS[0]}]}).to_string()});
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
