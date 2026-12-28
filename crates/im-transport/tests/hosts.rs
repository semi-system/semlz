use im_transport::{is_trusted, serves_files};
use url::Url;

#[test]
fn only_encrypted_links_to_the_service_are_trusted() {
    for good in [
        "https://zalo.me",
        "https://a.chat.zalo.me/x?y=1",
        "https://tt-chat3-wpa.zaloapp.com",
        "https://photo.zdn.vn/a.jpg",
        "https://s120.zadn.vn:443/a",
        "wss://ws1-msg.chat.zalo.me",
        "https://WPA.CHAT.ZALO.ME",
    ] {
        assert!(is_trusted(&Url::parse(good).unwrap()), "{good}");
    }
    for bad in [
        "http://zalo.me",
        "ws://ws1-msg.chat.zalo.me",
        "https://evilzalo.me",
        "https://zalo.me.evil.com",
        "https://user@zalo.me",
        "https://:pw@zalo.me",
        "https://1.2.3.4",
        "https://[::1]",
        "https://localhost",
        "https://zalo.me:8443",
        "file:///zalo.me",
    ] {
        assert!(!is_trusted(&Url::parse(bad).unwrap()), "{bad}");
    }
}

#[test]
fn files_come_from_more_places_than_credentials_go_to() {
    let url = |text: &str| Url::parse(text).unwrap();
    let files = url("https://file-stal-13.dlfl.vn/a/b");
    assert!(serves_files(&files) && !is_trusted(&files));
    assert!(serves_files(&url("https://f1-zpcloud.zdn.vn/a.jpg")));
    // Films, and what the service names besides.
    for domain in [
        "dlmd.me",
        "dlfl.me",
        "dlfl.info",
        "mdchat.me",
        "flchat.vn",
        "pchat.vn",
    ] {
        let place = url(&format!("https://video-stal-3.{domain}/a.mp4"));
        assert!(serves_files(&place) && !is_trusted(&place), "{domain}");
    }
    for bad in [
        "http://file.dlfl.vn/a",
        "https://dlfl.vn.example.com/a",
        "https://evildlfl.vn/a",
        "https://a:b@x.dlfl.vn/",
    ] {
        assert!(!serves_files(&url(bad)), "{bad}");
    }
}
