//! A real engine with a server of its own, for tests of the interface.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use im_engine::{Engine, EngineConfig, FileSecrets, Waker};
use im_model::ErrorCode;
use im_testserver::TestServer;

use crate::Core;

/// The person who signs in, and the one who writes to them.
const ME: &str = "1000001";
const FRIEND: &str = "1000002";
/// Someone else who uses the same computer.
const OTHER: &str = "2000001";

pub(crate) fn start(waker: Arc<dyn Waker>, data_dir: &Path) -> Result<Core, ErrorCode> {
    let server = TestServer::start();
    let friends = [
        (FRIEND, "Đỗ Ngọc Ánh"),
        ("1000003", "Lê Phượng"),
        ("1000004", "Võ Tường Vy"),
    ];
    server.add_user(ME, "Minh Hà", &friends);
    server.set_password(ME, "0900000001", "đúng rồi");
    server.add_user(OTHER, "Shop Hoa Cúc", &friends);
    let (config, _) = EngineConfig::standard(data_dir, "semlz-test");
    let config = EngineConfig {
        auth_url: server.url(),
        password_url: server.url(),
        http: server.client(),
        secrets: Arc::new(FileSecrets::new(data_dir)),
        ..config
    };
    let mut core = Core::new(Engine::new(config, waker)?, false);
    core.server = Some(server);
    Ok(core)
}

pub(crate) fn tell(server: &TestServer, action: &str, argument: &str) {
    match action {
        "scan" => server.scan_as(ME),
        "scan as other" => server.scan_as(OTHER),
        "write to other" => {
            server.push(OTHER, FRIEND, argument);
        }
        "change code" => server.change_code(),
        "decline" => server.decline_codes(argument == "yes"),
        // `<sender>:<text>`, or only a text from the usual friend.
        "write" => {
            let (from, text) = argument.split_once(':').unwrap_or((FRIEND, argument));
            server.push(ME, from, text);
        }
        // `<type>:<content as JSON>`
        "send other" => {
            let (kind, content) = argument.split_once(':').expect("a type");
            let content = serde_json::from_str(content).expect("JSON");
            server.push_other(ME, FRIEND, kind, content);
        }
        "react" => server.react(ME, FRIEND, &server.last_message(), argument),
        "recall" => server.recall(ME, FRIEND, &server.last_message()),
        "expire" => server.expire(ME),
        "renew" => server.renew(ME),
        "refuse" => server.refuse_messages(ME, argument.parse().ok()),
        "swallow" => server.swallow_messages(ME, argument == "yes"),
        "lose replies" => server.lose_replies(ME, argument == "yes"),
        "delay" => {
            let ms = argument.parse().expect("milliseconds");
            server.delay_replies(ME, Duration::from_millis(ms));
        }
        _ => panic!("unknown action"),
    }
}
