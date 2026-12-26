# Semlz cột mốc 1: Đăng nhập và nhắn tin. Implementation Plan

**Goal:** Đăng nhập bằng mã QR, nhận và gửi tin nhắn chữ thật, lưu mã hóa trên máy; lõi chạy được nhiều tài khoản đồng thời.

**Architecture:** Mỗi tài khoản là một `AccountSession` sở hữu toàn bộ thông tin xác thực, cơ sở dữ liệu và WebSocket của nó. `im-engine` nối các module chức năng; mọi kiểm thử tự động dùng máy chủ giả.

**Tech Stack:** Như cột mốc 0, thêm tokio, reqwest (rustls), tokio-tungstenite, RustCrypto, rusqlite với SQLCipher, keyring, zeroize; `axum` cho máy chủ giả.

**Spec:** `docs/specs/2026-12-26-semlz-client-design.md`

**Cần xong trước:** `docs/plans/2026-12-26-m0-foundation.md`

## Global Constraints

- Mọi ràng buộc của kế hoạch cột mốc 0.
- Kiểm thử tự động không gọi máy chủ Zalo. Chỉ người dùng quét QR, bằng tài khoản phụ.
- Hồ sơ phiên mặc định: `type = 23`, `client_version = 690`, User-Agent `ZaloPC-linux-23v690`. Các giá trị này chỉ nằm trong `SessionProfile`.
- Mọi hàm chạm dữ liệu tài khoản nhận `&AccountSession` hoặc một phần của nó. Không `static` có trạng thái thay đổi trong module tầng 1 và 2.
- Nhật ký không chứa nội dung tin, cookie, khóa, số điện thoại hay mã thiết bị. Kiểu bí mật không cài `Debug` thật.
- Cookie chỉ gửi qua HTTPS tới `zalo.me`, `zaloapp.com`, `zdn.vn`, `zadn.vn` và tên miền con.
- Mã lỗi `600` và `-102` nghĩa là hết phiên. Không lỗi nào khác được coi là hết phiên.
- Không tự gửi lại tin khi không rõ kết quả.

## Review Focus

- Bản sao tin của mình về qua WebSocket trước khi HTTP trả lời: chỉ một dòng (Task 6).
- Quét QR bằng tài khoản đã đăng nhập sẵn: dùng lại phiên và lịch sử cũ, không tạo tài khoản thứ hai (Task 8).
- Máy ngủ rồi thức: nối lại ngay, không chờ hết thời gian chết (Task 7).
- Kho khóa hệ điều hành bị từ chối hoặc mất khóa: báo rõ, không xóa hay ghi đè cơ sở dữ liệu (Task 5).
- Tin loại chưa hỗ trợ (ảnh, nhãn dán, mã hóa đầu cuối): hiện dòng thay thế, giữ nội dung gốc (Task 6).

---

### Task 1: Tài liệu giao thức

**Files:**
- Create: `docs/protocol/{README,envelope,login,realtime,conversations,messages}.md`, `docs/protocol/fixtures/*.json`

**Interfaces:**
- Produces: nguồn duy nhất cho giá trị giao thức ở các task sau. Mỗi mục ghi nguồn đã đối chiếu và mức tin cậy: "đã thấy chạy thật", "suy luận", "chưa rõ".

- [ ] **Step 1:** Viết `envelope.md`. Trước đăng nhập: khóa tĩnh, cách tạo `zcid`, `zcid_ext`, khóa yêu cầu, `signkey = md5("zsecure" + tag + các giá trị xếp theo tên khóa)`; `nretry` thêm sau khi ký. Sau đăng nhập: `params` là base64 của AES-CBC, IV toàn 0, khóa là `zpw_enk` giải base64. Phản hồi có thể lồng `{error_code, data}` hai lớp, và `data` có thể là chuỗi JSON.
- [ ] **Step 2:** Viết `login.md`:
  - `GET https://wpa.chat.zalo.me/api/login/reqqr`, tag `reqqr`, thân mã hóa gồm `language, client_time, imei, computer_name, logged_uids, self_g: 0, qr_form: 0`; `client_time` tính bằng giây. Kết quả: `base64_qr, token_id, chk_wait_scan, chk_wait_cfirm, qr_timeout` (mặc định 180).
  - Hỏi vòng `chk_wait_scan` rồi `chk_wait_cfirm`: HTTP 408 là đang chờ, nghỉ 800 ms. Phản hồi có `ntk` hoặc mã `-20` kèm địa chỉ mới nghĩa là mã QR đã đổi. Mã 18012 khi xin QR là bị giới hạn, kèm `time_left` mili giây.
  - Xác nhận xong khi có cookie `zpw_sek`.
  - `GET .../api/login/getLoginInfo`, tag `getlogininfo`, thân `imei, computer_name, language, ts`. Kết quả: `uid, zpw_enk, zpw_ws, zpw_service_map_v3, send2me_id`.
- [ ] **Step 3:** Viết `realtime.md`: địa chỉ `<zpw_ws>/?zpw_ver=690&zpw_type=23&t=<ms>` (dấu `/` bắt buộc); khung `u8 version=1, u16 cmd little-endian, u8 subCmd, JSON`; bốn kiểu `encrypt` 0–3; khóa nằm ở khung `cmd 1`; danh sách hàng đợi ở `data.qCmds` và `data.ctrl_qCmds`; lệnh kéo `{first, reqId, lastId, preIds}`; nhịp tim `cmd 2, sub 1`, mặc định 90 giây, máy chủ có thể đề nghị và giới hạn trong 30–150 giây. Mã lệnh: 501/521 tin mới riêng/nhóm, 510/511 kéo tin, 502/522 trạng thái.
- [ ] **Step 4:** Viết `conversations.md`: `GET friend /api/social/friend/getfriends` với `incInvalid 1, page 1, count 20000, avatar_size 160, actiontime 0, imei`; `GET group /api/group/getlg/v4` trả `gridVerMap`; `POST group /api/group/getmg-v2` với `gridVerMap` là chuỗi JSON mọi giá trị bằng 0, trả `gridInfoMap` và `removedsGroup`; `GET conversation /api/preloadconvers/get-last-msgs`; `GET group /api/group/history` với `grid, count`.
- [ ] **Step 5:** Viết `messages.md`: `POST chat /api/message/sms` với `toid, message, clientId, imei, ttl: 0`; `POST group /api/group/sendmsg` với `grid, message, clientId, imei, visibility: 0`; trường tin đến `msgId, cliMsgId, uidFrom, idTo, dName, ts, msgType, content`; `uidFrom` bằng `"0"` hoặc mã của mình là tin gửi đi; tin nhóm nằm ở `groupMsgs` và `idTo` là mã nhóm; loại chữ là `webchat`. Ghi quy tắc nhận diện trùng như Task 6.
- [ ] **Step 6:** Tạo dữ liệu mẫu tự đặt cho từng phản hồi, dùng mã giả như `1000001`. Chạy `grep -rE "zpw_sek=|[0-9]{15,}" docs/protocol`, kỳ vọng không có kết quả.
- [ ] **Step 7:** Commit `docs: describe the login and messaging protocol`.

---

### Task 2: `im-crypto`

**Files:** Create `crates/im-crypto/src/{lib,request,session,frame}.rs`; Test `crates/im-crypto/tests/vectors.rs`

**Interfaces:**
- Produces:

```rust
pub struct RequestCipher;                         // mã hóa trước đăng nhập
impl RequestCipher {
    pub fn new(api_type: u32, device_id: &str, first_launch_ms: i64, ext: &str) -> Self;
    pub fn random_ext() -> String;                // 12 ký tự hex từ CSPRNG
    pub fn zcid(&self) -> &str;
    pub fn seal(&self, json: &str) -> String;
    pub fn open(&self, data_b64: &str) -> Result<Vec<u8>, CryptoError>;
}
pub fn sign(tag: &str, params: &BTreeMap<String, String>) -> String;
pub struct SessionKey(/* Zeroizing, 16 hoặc 32 byte */);
impl SessionKey {
    pub fn from_base64(s: &str) -> Result<Self, CryptoError>;
    pub fn seal(&self, plain: &[u8]) -> String;
    pub fn open(&self, data_b64: &str) -> Result<Vec<u8>, CryptoError>;
}
pub fn open_frame(key: Option<&[u8]>, encrypt: u8, data: &str) -> Result<Vec<u8>, CryptoError>;
pub const MAX_INFLATED: usize = 16 * 1024 * 1024;
```

- [ ] **Step 1:** Viết `vectors.rs`. Các giá trị dưới đây được tính độc lập bằng OpenSSL và hashlib:

```rust
let c = RequestCipher::new(23, "device-0001", 1766700000000, "0a1b2c3d4e");
assert_eq!(c.zcid(), "41E17AEBD881E206712820F0A19C3FFD64C69DB94988BFDB8152E18A3397B4EB");
assert_eq!(c.seal(r#"{"language":"vi"}"#), "ZC2IrGVGiwqMc8IK0HWz6rZiYYSTwSmTVudylnmh3kQ=");
// sign("getserverinfo", {imei: "device-0001", type: "23", client_version: "690", computer_name: "PC"})
assert_eq!(sig, "1d1b829141921b031167bcac98db7fb4");
let k = SessionKey::from_base64("AAECAwQFBgcICQoLDA0ODw==").unwrap();
assert_eq!(k.seal(r#"{"message":"Xin chào"}"#.as_bytes()), "jGs09498lMxCKa3/4Lc+6uRI2Ey+uDuC+wG//N/oyIk=");
```

  Thêm: `open_reverses_seal`, `wrong_key_is_error_not_panic`, `session_key_rejects_15_bytes`, `debug_output_hides_key`, `frame_types_0_to_3_round_trip`, `frame_accepts_gzip_zlib_and_raw_deflate`, `frame_with_flipped_bit_is_rejected`, `inflate_bomb_stops_at_limit`, `encrypted_frame_without_key_is_error`.
- [ ] **Step 2:** Chạy `cargo test -p im-crypto`, kỳ vọng FAIL.
- [ ] **Step 3:** Viết module theo `docs/protocol/envelope.md`. Khung kiểu 2 và 3: `iv(16) | aad(16) | bản mã và thẻ`, AES-GCM với IV 16 byte.
- [ ] **Step 4:** Chạy lại, kỳ vọng PASS. Commit `feat(crypto): add request, session and frame ciphers`.

---

### Task 3: `im-transport`

**Files:** Create `crates/im-transport/src/{lib,http,hosts,frame,socket,backoff,session}.rs`; Test `crates/im-transport/tests/{hosts,http,socket}.rs`

**Interfaces:**
- Consumes: `open_frame`, `SessionKey`.
- Produces:

```rust
pub struct Credentials { /* cookie, xóa khi hủy */ }
impl Credentials { pub fn absorb(&mut self, headers: &HeaderMap); pub fn has(&self, name: &str) -> bool; }
pub struct HttpClient;                            // dùng chung, không có kho cookie
impl HttpClient {
    pub async fn get(&self, url: Url, cred: Option<&Credentials>) -> Result<Reply, NetError>;
    pub async fn post_form(&self, url: Url, form: &[(&str, &str)], cred: Option<&Credentials>) -> Result<Reply, NetError>;
}
pub struct Reply { pub status: u16, pub headers: HeaderMap, pub body: Bytes }
pub enum NetError { Offline, Timeout { sent: bool }, Tls, BlockedHost, Http(u16), Protocol(String) }
pub struct Frame { pub cmd: u16, pub sub: u8, pub body: serde_json::Value }
pub struct Socket;
impl Socket {
    pub async fn connect(url: Url, cred: &Credentials, user_agent: &str) -> Result<Self, NetError>;
    pub async fn next(&mut self) -> Result<Option<Frame>, NetError>;
    pub async fn send(&mut self, cmd: u16, sub: u8, body: &Value) -> Result<(), NetError>;
}
// session.rs: đặt ở tầng 1 để chat, contacts và auth cùng dùng mà không gọi nhau
pub struct SessionProfile { pub api_type: u32, pub api_version: u32, pub user_agent: String, pub computer_name: String }
pub struct DeviceIdentity { pub device_id: String, pub first_launch_ms: i64 }   // UUID v4 + "-" + md5(user_agent)
pub struct Endpoints { pub auth: Url, pub sockets: Vec<Url>, pub services: HashMap<String, Vec<Url>> }
pub struct AuthorizedSession { pub remote_uid: String, pub display_name: String, pub key: SessionKey,
    pub credentials: Credentials, pub endpoints: Endpoints, pub identity: DeviceIdentity, pub profile: SessionProfile }
pub struct Backoff;   // 1 giây, gấp đôi, trần 30 giây; next(unit: f64) -> Duration
```

- [ ] **Step 1:** Viết `hosts.rs` cho `fn is_trusted(&Url) -> bool`: nhận `https://a.chat.zalo.me/x`, `https://zalo.me`; từ chối `http://zalo.me`, `https://evilzalo.me`, `https://zalo.me.evil.com`, `https://u@zalo.me`, `https://1.2.3.4`, cổng khác 443.
- [ ] **Step 2:** Viết `http.rs` và `socket.rs` với máy chủ cục bộ: `credentials_are_sent_only_when_passed`, `two_credentials_never_mix` (200 yêu cầu xen kẽ), `redirect_to_untrusted_host_is_blocked`, `timeout_after_body_sent_reports_sent_true`, `connect_refused_reports_offline`, `frame_header_is_little_endian` (510 thành `01 fe 01 01`), `key_from_first_frame_decrypts_later_frames`, `new_connection_does_not_reuse_old_key`, `short_or_non_json_frame_is_skipped_not_fatal`.
- [ ] **Step 3:** Chạy, kỳ vọng FAIL.
- [ ] **Step 4:** Viết module. Feature `test-support` cho phép địa chỉ loopback; bản phát hành không bật. Chờ kết nối 15 giây, chờ phản hồi 20 giây.
- [ ] **Step 5:** Chạy lại, kỳ vọng PASS. Commit `feat(transport): add HTTP and WebSocket clients without shared state`.

---

### Task 4: `im-store`

**Files:** Create `crates/im-store/src/{lib,schema,messages,conversations,cursors}.rs`; Test `crates/im-store/tests/*.rs`

**Interfaces:**
- Produces:

```rust
pub struct DbKey(/* 32 byte, Zeroizing */);
pub struct Store;                                 // Clone rẻ; mọi hàm ghi đi qua một luồng
impl Store {
    pub fn open(path: &Path, key: &DbKey) -> Result<Self, StoreError>;
    pub async fn apply(&self, batch: Vec<IncomingMessage>, cursor: Option<Cursor>) -> Result<Vec<ConversationId>, StoreError>;
    pub async fn insert_outgoing(&self, conv: &ConversationId, client_id: u64, body: &str, ts_ms: i64) -> Result<i64, StoreError>;
    pub async fn set_outgoing_state(&self, client_id: u64, state: MessageState, server_id: Option<&str>) -> Result<(), StoreError>;
    pub async fn window(&self, conv: &ConversationId, before: Option<(i64, i64)>, limit: usize) -> Result<Vec<MessageRow>, StoreError>;
    pub async fn conversations(&self) -> Result<Vec<ConversationSummary>, StoreError>;
    pub async fn upsert_titles(&self, titles: Vec<(ConversationId, String)>) -> Result<(), StoreError>;
    pub async fn mark_read(&self, conv: &ConversationId) -> Result<(), StoreError>;
    pub async fn cursors(&self) -> Result<Vec<Cursor>, StoreError>;
    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<MessageRow>, StoreError>;
    pub async fn close(self) -> Result<(), StoreError>;
}
pub struct IncomingMessage { pub conversation: ConversationId, pub server_id: String, pub client_id: Option<u64>,
    pub sender_id: String, pub sender_name: String, pub body: String, pub kind: MessageKind,
    pub ts_ms: i64, pub outgoing: bool, pub raw: Option<String>, pub live: bool }
pub struct Cursor { pub cmd: u16, pub sub: u8, pub last_id: String }
pub enum StoreError { WrongKey, Corrupt, Busy, Io(String), NewerSchema(u32) }
```

- [ ] **Step 1:** Viết kiểm thử:
  - Mã hóa: `file_has_no_plaintext` (tìm chuỗi đã ghi trong `.db` và `-wal`), `wrong_key_returns_wrong_key_and_leaves_file_unchanged`.
  - Trùng lặp: `same_server_id_twice_is_one_row`, `echo_merges_into_outgoing_row`, `echo_before_http_reply_merges`, `same_text_same_time_different_ids_are_two_rows`, `same_server_id_in_two_conversations_are_two_rows`.
  - Thứ tự: `window_orders_by_time_then_id`, `window_pages_without_gap_or_overlap` (10.000 tin, trang 50).
  - Chưa đọc: `live_incoming_increments_unread`, `outgoing_and_duplicates_do_not`, `mark_read_clears`.
  - Con trỏ: `cursor_and_messages_commit_together` (lỗi giữa giao dịch thì không gì được lưu).
  - Tìm kiếm: `search_ignores_accents` (`"duong"` tìm ra `"Đường"`), `search_handles_quotes_and_operators` (`"a" OR *`).
  - Lược đồ: `newer_schema_is_refused`, `migrates_from_v1_fixture`.
- [ ] **Step 2:** Chạy, kỳ vọng FAIL.
- [ ] **Step 3:** Viết module bằng `rusqlite` với `bundled-sqlcipher-vendored-openssl`. WAL, `synchronous = NORMAL`, cache 4 MB luồng ghi và 2 MB luồng đọc. Phiên bản lược đồ ở `user_version`. Cột tìm kiếm lưu chữ đã bỏ dấu, chuyển thường, `đ` thành `d`.
- [ ] **Step 4:** Chạy lại, kỳ vọng PASS. Thêm phép đo: ghi 10.000 tin theo lô 500 dưới 2 giây ở bản release.
- [ ] **Step 5:** Commit `feat(store): add encrypted message store`.

---

### Task 5: `im-auth`

**Files:** Create `crates/im-auth/src/{lib,qr,vault,secrets}.rs`; Test `crates/im-auth/tests/{qr,vault}.rs`

**Interfaces:**
- Consumes: `RequestCipher`, `sign`, `HttpClient`, `DbKey`, và `SessionProfile`, `DeviceIdentity`, `AuthorizedSession` của `im-transport`.
- Produces:

```rust
pub enum LoginState { Requesting, WaitingScan { png: Vec<u8>, expires_at_ms: i64 }, WaitingConfirm { name: String },
    Authorized, Expired, Limited { retry_after_s: u32 }, Failed(ErrorCode) }
pub async fn login_with_qr(http: &HttpClient, auth: Url, profile: SessionProfile,
    states: watch::Sender<LoginState>, cancel: CancellationToken) -> Result<AuthorizedSession, ErrorCode>;
pub async fn refresh(http: &HttpClient, s: &mut AuthorizedSession) -> Result<(), ErrorCode>;
pub trait SecretStore: Send + Sync { fn get(&self, k: &str) -> Result<Option<Vec<u8>>, SecretError>;
    fn set(&self, k: &str, v: &[u8]) -> Result<(), SecretError>; fn delete(&self, k: &str) -> Result<(), SecretError>; }
pub struct Vault;   // new(dir, account, Arc<dyn SecretStore>); save, load, delete, db_key
```

- [ ] **Step 1:** Viết `qr.rs` với máy chủ giả: `happy_path_emits_states_in_order`, `rotated_qr_emits_new_image`, `http_408_keeps_waiting`, `limited_reports_seconds` (`time_left 45000` thành 45), `declined_on_phone_is_expired`, `cancel_stops_polling` (không có yêu cầu nào sau khi hủy), `two_logins_in_parallel_have_different_device_ids_and_cookies`.
- [ ] **Step 2:** Viết `vault.rs` với `SecretStore` trong bộ nhớ: `round_trip`, `session_file_has_no_plaintext`, `accounts_use_different_keys`, `missing_key_is_error_and_file_is_kept`, `denied_keychain_is_error_and_file_is_kept`, `interrupted_write_keeps_previous_session`, `delete_removes_file_and_key`.
- [ ] **Step 3:** Chạy, kỳ vọng FAIL.
- [ ] **Step 4:** Viết module. `session.bin` mã hóa XChaCha20-Poly1305, ghi tệp tạm rồi đổi tên. `SecretStore` thật dùng `keyring`; Linux không có Secret Service thì dùng tệp `0600` và trả cờ `weak_protection` để giao diện báo.
- [ ] **Step 5:** Chạy lại, kỳ vọng PASS. Commit `feat(auth): add QR login, device identity and session vault`.

---

### Task 6: `im-contacts` và `im-chat`

**Files:** Create `crates/im-contacts/src/lib.rs`, `crates/im-chat/src/{lib,parse,send,preload}.rs`; Test `crates/im-chat/tests/*.rs`, `crates/im-contacts/tests/directory.rs`

**Interfaces:**
- Consumes: `AuthorizedSession`, `HttpClient` (`im-transport`), `Store`, `IncomingMessage` (`im-store`).
- Produces:

```rust
// im-contacts: chỉ phần tên cần cho danh sách hội thoại
pub async fn fetch_directory(http: &HttpClient, s: &AuthorizedSession) -> Result<Vec<(ConversationId, String)>, ErrorCode>;
// im-chat
pub fn parse_messages(data: &Value, self_uid: &str, live: bool) -> Vec<IncomingMessage>;
pub async fn preload(http: &HttpClient, s: &AuthorizedSession) -> Result<Vec<IncomingMessage>, ErrorCode>;
pub async fn group_history(http: &HttpClient, s: &AuthorizedSession, group: &str, count: u32) -> Result<Vec<IncomingMessage>, ErrorCode>;
pub enum SendOutcome { Accepted { server_id: Option<String> }, Rejected(ErrorCode), Uncertain }
pub async fn send_text(http: &HttpClient, s: &AuthorizedSession, to: &ConversationId, client_id: u64, text: &str) -> SendOutcome;
pub struct ClientIds;   // next() -> u64: mili giây hiện tại, luôn tăng
```

- [ ] **Step 1:** Viết kiểm thử phân tích từ dữ liệu mẫu: `direct_incoming_and_outgoing`, `group_uses_group_id_not_sender`, `numeric_and_string_ids_are_equal`, `zero_or_missing_id_is_skipped`, `unknown_type_becomes_unsupported_with_raw`, `e2ee_message_is_unsupported`, `one_bad_item_does_not_drop_the_rest`.
- [ ] **Step 2:** Viết kiểm thử gửi: `direct_and_group_use_their_own_endpoint_and_fields`, `accepted_returns_server_id`, `nonzero_error_is_rejected`, `code_600_is_session_expired`, `timeout_after_send_is_uncertain`, `refused_connection_is_rejected_network`, `empty_or_blank_text_is_rejected_without_request`, `client_ids_strictly_increase` (10.000 mã trên 4 luồng).
- [ ] **Step 3:** Viết kiểm thử danh bạ: `merges_friends_and_groups`, `removed_groups_are_dropped`, `friend_failure_still_returns_groups`.
- [ ] **Step 4:** Chạy, kỳ vọng FAIL. Viết hai module theo `docs/protocol/`. Tin loại chưa hỗ trợ có `body` là `"Tin nhắn chưa được hỗ trợ"`, tin mã hóa đầu cuối là `"Tin nhắn mã hóa đầu cuối chưa được hỗ trợ"`.
- [ ] **Step 5:** Chạy lại, kỳ vọng PASS. Commit `feat(chat): parse, preload and send text messages`.

---

### Task 7: Vòng realtime

**Files:** Create `crates/im-chat/src/realtime.rs`; Test `crates/im-chat/tests/realtime.rs`

**Interfaces:**
- Produces:

```rust
pub enum LinkState { Connecting, Online, Offline { retry_at_ms: i64 }, Expired }
pub enum RealtimeEvent { Link(LinkState), Stored(Vec<ConversationId>) }
pub async fn run(session: Arc<AuthorizedSession>, store: Store, events: mpsc::Sender<RealtimeEvent>, cancel: CancellationToken);
```

- [ ] **Step 1:** Viết kiểm thử với máy chủ WebSocket giả và đồng hồ tokio tạm dừng: `pulls_only_queues_listed_by_server`, `follows_pages_until_done`, `stops_when_cursor_does_not_move`, `resumes_from_saved_cursor_after_restart`, `duplicate_push_and_pull_store_once`, `reconnects_with_backoff_1_2_4_up_to_30`, `backoff_resets_after_10s_online`, `code_600_ends_with_expired_and_no_retry`, `silent_socket_reconnects_after_75s`, `wall_clock_jump_reconnects_immediately` (lệch hơn 15 giây), `heartbeat_interval_is_clamped` (180000 ms thành 150 giây, 10 giây thành 30), `cancel_ends_within_1s`.
- [ ] **Step 2:** Chạy, kỳ vọng FAIL.
- [ ] **Step 3:** Viết `run`. Tin và con trỏ ghi bằng một lần gọi `Store::apply`. Tối đa 150 trang mỗi hàng đợi mỗi lần nối. Kênh sự kiện dung lượng 64; đầy thì vòng realtime chờ, vì dữ liệu đã nằm trong cơ sở dữ liệu.
- [ ] **Step 4:** Chạy lại, kỳ vọng PASS. Commit `feat(chat): keep messages in sync over WebSocket`.

---

### Task 8: `AccountSession` và nhiều tài khoản

**Files:** Create `crates/im-engine/src/{accounts,session,login,commands}.rs`, `crates/im-testserver/**`; Modify `crates/im-engine/src/lib.rs`, `tools/check_deps.py` (`im-testserver` chỉ được dùng trong dev-dependencies); Test `crates/im-engine/tests/{two_accounts,lifecycle,sending}.rs`

**Interfaces:**
- Produces:

```rust
pub struct EngineConfig { pub data_dir: PathBuf, pub auth_url: Url, pub profile: SessionProfile, pub secrets: Arc<dyn SecretStore> }
pub enum AccountStatus { Connecting, Online, Offline, Expired }
pub struct AccountInfo { pub id: AccountId, pub display_name: String, pub status: AccountStatus, pub unread: u32 }
impl Engine {
    pub fn new(config: EngineConfig, waker: Arc<dyn Waker>) -> Result<Engine, ErrorCode>;   // khôi phục mọi tài khoản đã lưu
    pub fn account_infos(&self) -> Vec<AccountInfo>;
    pub fn start_login(&self) -> LoginId;
    pub fn login_state(&self, id: LoginId) -> LoginState;
    pub fn cancel_login(&self, id: LoginId);
    pub fn send_text(&self, account: &AccountId, conv: &ConversationId, text: String) -> RequestId;
    pub fn retry_send(&self, account: &AccountId, local_id: i64) -> RequestId;
    pub fn mark_read(&self, account: &AccountId, conv: &ConversationId) -> RequestId;
    pub fn sign_out(&self, account: &AccountId) -> RequestId;        // giữ lịch sử
    pub fn delete_data(&self, account: &AccountId) -> RequestId;
    pub async fn shutdown(self);
}
// Change thêm: Login(LoginId)
```

- [ ] **Step 1:** Viết `im-testserver`: phục vụ mọi điểm cuối ở Task 1 cho nhiều người dùng giả; ghi lại cookie của từng yêu cầu; có hàm `push(user, message)`, `expire(user)`, `drop_socket(user)`, `delay_reply(user, Duration)`.
- [ ] **Step 2:** Viết `two_accounts.rs`, bài kiểm thử bắt buộc của bản thiết kế:

```rust
// A và B trực tuyến; mỗi bên nhận 500 tin và gửi 50 tin, xen kẽ
assert!(server.requests().iter().all(|r| r.cookie_user == r.payload_user));
assert_eq!(store_message_count(a), 550); assert_eq!(store_message_count(b), 550);
assert!(!db_contains_sender(a, "chỉ có ở B"));
// đăng xuất A khi B đang nhận tin
assert_eq!(server.connection_count(b), 1);          // B không nối lại lần nào
assert_eq!(store_message_count(b), expected_b);
```

- [ ] **Step 3:** Viết `lifecycle.rs`: `restores_accounts_without_qr`, `scanning_a_known_account_reuses_its_history`, `cancelled_login_leaves_no_files`, `expired_account_keeps_history_and_can_relogin`, `sign_out_keeps_database`, `delete_data_removes_folder_and_keys`, `one_corrupt_account_does_not_block_others`, `background_account_holds_no_message_window`, `late_result_after_sign_out_is_ignored`.
- [ ] **Step 4:** Viết `sending.rs`: `message_is_visible_before_reply`, `states_follow_outcome` (Sent, Failed, Uncertain), `uncertain_becomes_sent_when_echo_arrives`, `nothing_is_resent_automatically`, `sending_rows_become_uncertain_after_restart`.
- [ ] **Step 5:** Chạy, kỳ vọng FAIL.
- [ ] **Step 6:** Viết các tệp. Mỗi `AccountSession` có một `CancellationToken` và một `TaskTracker`; đăng xuất là hủy, chờ tác vụ xong (tối đa 5 giây), đóng `Store`, rồi xóa bí mật. `accounts.json` chỉ chứa `AccountId`, tên hiển thị và thứ tự. `AccountId` gắn với mã Zalo qua mã băm có muối riêng của máy.
- [ ] **Step 7:** Chạy lại, kỳ vọng PASS; chạy `two_accounts` 20 lần liên tiếp để bắt lỗi thời điểm. Commit `feat(engine): run independent account sessions`.

---

### Task 9: Giao diện đăng nhập và nhắn tin

**Files:** Modify `crates/im-bridge/src/lib.rs`, `app/core/*`, `app/models/*`, `app/ui/*`; Create `app/ui/{Login,Composer,AccountStatus}.qml`, `app/models/LoginController.{h,cpp}`; Test `app/tests/{tst_login,tst_composer}.cpp`

**Interfaces:**
- Consumes: API của Task 8.
- Produces: `LoginController` với `state`, `qrImage`, `scannedName`, `secondsLeft`, `start()`, `cancel()`; `CoreClient::sendText(account, conversationKey, text)`.

- [ ] **Step 1:** Vẽ phác hai màn hình (đăng nhập, nhắn tin) ở chế độ sáng và tối, đưa người dùng duyệt. Chỉ làm tiếp khi được duyệt.
- [ ] **Step 2:** Viết kiểm thử: `qrStateDrivesScreen`, `expiredOffersNewCode`, `enterSendsShiftEnterAddsLine`, `enterDuringImeCompositionDoesNotSend`, `draftIsKeptPerConversation`, `failedMessageOffersRetry`, `uncertainMessageAsksBeforeRetry`, `sendIsDisabledWhenExpired`.
- [ ] **Step 3:** Chạy, kỳ vọng FAIL. Viết mã.
- [ ] **Step 4:** Dùng đúng các câu chữ sau:
  - Trước khi đăng nhập: `"Đây là ứng dụng không chính thức. Zalo có thể hạn chế tài khoản dùng ứng dụng bên thứ ba, và Zalo PC của tài khoản này sẽ bị đăng xuất."`
  - Hết phiên: `"Phiên đăng nhập đã hết hạn. Quét lại mã QR để tiếp tục, lịch sử vẫn được giữ."`
  - Không rõ kết quả gửi: `"Chưa rõ tin đã gửi hay chưa. Kiểm tra trên điện thoại trước khi gửi lại."`
- [ ] **Step 5:** Chạy kiểm thử, kỳ vọng PASS. Chụp ảnh hai màn hình, sáng và tối. Commit `feat(app): add login and messaging screens`.

---

### Task 10: Kiểm chứng thật và chốt số đo

**Files:** Create `docs/testing/live-m1.md`; Modify `docs/performance/baseline.md`, `docs/protocol/*` (cập nhật mức tin cậy)

- [ ] **Step 1:** Viết kiểm thử `logs_contain_no_secrets`: chạy kịch bản hai tài khoản ở mức nhật ký cao nhất, tìm cookie, khóa, mã thiết bị và nội dung tin đã biết; kỳ vọng không thấy.
- [ ] **Step 2:** Chạy `tools/check.sh` và bộ đo với cơ sở dữ liệu 1.000 hội thoại, thêm một tài khoản nền. Kỳ vọng: trong ngân sách, tài khoản nền ≤ 10 MB.
- [ ] **Step 3:** Người dùng thực hiện danh sách trong `live-m1.md` bằng tài khoản phụ: quét QR; nhận và gửi tin riêng và nhóm; tắt mạng rồi bật lại; cho máy ngủ rồi mở; khởi động lại không cần quét; gửi từ điện thoại và thấy trên máy; gõ tiếng Việt nhanh. Ghi đạt hay không cho từng mục.
- [ ] **Step 4:** Sai khác so với tài liệu giao thức thì sửa tài liệu trước, thêm dữ liệu mẫu đã ẩn danh, viết kiểm thử tái hiện, rồi mới sửa mã.
- [ ] **Step 5:** Commit `docs: record live verification for milestone 1`.

## Xong cột mốc 1 khi

`tools/check.sh` xanh, mọi mục trong `live-m1.md` đạt với tài khoản thật, và bài kiểm thử hai tài khoản qua 20 lần liên tiếp.
