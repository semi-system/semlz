use im_transport::is_trusted;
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
