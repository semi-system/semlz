# Semlz milestone 1: signing in and messaging. Implementation Plan

**Goal:** Sign in with a QR code, receive and send real text messages, keep them encrypted on this computer; the core runs several accounts at the same time.

**Architecture:** Each account is an `AccountSession` that owns all of its credentials, database and WebSocket. `im-engine` connects the functional modules; every automatic test uses a fake server.

**Tech Stack:** As in milestone 0, plus tokio, reqwest (rustls), tokio-tungstenite, RustCrypto, rusqlite with SQLCipher, keyring, zeroize; `axum` for the fake server.

**Spec:** `docs/specs/2026-12-26-semlz-client-design.md`

**To be finished before:** `docs/plans/2026-12-26-m0-foundation.md`

## Global Constraints

- Every constraint of the plan for milestone 0.
- Automatic tests never call Zalo's servers. Only the user scans the QR code, with a spare account.
- Default session profile: `type = 23`, `client_version = 690`, User-Agent `ZaloPC-linux-23v690`. These values are only in `SessionProfile`.
- Every function that touches account data takes `&AccountSession` or a part of it. No mutable `static` in modules of layers 1 and 2.
- The log holds no message contents, cookies, keys, phone numbers or device ids. Secret types have no real `Debug`.
- Cookies only go over HTTPS to `zalo.me`, `zaloapp.com`, `zdn.vn`, `zadn.vn` and their subdomains.
- The error codes `600` and `-102` mean that the session has ended. No other error does.
- A message is never sent again automatically when the result is unclear.

## Review Focus

- The copy of our own message comes over the WebSocket before HTTP answers: one row only (Task 6).
- Scanning with an account that is signed in already: its session and history are used, and no second account appears (Task 8).
- The computer sleeps and wakes: reconnect at once instead of waiting for the timeout (Task 7).
- The system's key store refuses or has lost the key: say so clearly, and do not delete or overwrite the database (Task 5).
- Unsupported messages (pictures, stickers, end-to-end encryption): show a line in their place and keep the original (Task 6).

---

### Task 1: Protocol documents

**Files:**
- Create: `docs/protocol/{README,envelope,login,realtime,conversations,messages}.md`, `docs/protocol/fixtures/*.json`

**Interfaces:**
- Produces: the only source of protocol values for the later tasks. Every item notes its source and how sure it is: "seen working", "inferred", "unclear".

- [ ] **Step 1:** Write `envelope.md`. Before signing in: the fixed key, how `zcid`, `zcid_ext` and the request key are made, `signkey = md5("zsecure" + tag + the values in order of their names)`; `nretry` is added after signing. After signing in: `params` is AES-CBC in base64 with an IV of zeros, and the key is `zpw_enk` decoded from base64. Answers may nest `{error_code, data}` twice, and `data` may be JSON as text.
- [ ] **Step 2:** Write `login.md`:
  - `GET https://wpa.chat.zalo.me/api/login/reqqr`, tag `reqqr`, sealed body with `language, client_time, imei, computer_name, logged_uids, self_g: 0, qr_form: 0`; `client_time` is in seconds. Result: `base64_qr, token_id, chk_wait_scan, chk_wait_cfirm, qr_timeout` (180 by default).
  - Ask `chk_wait_scan` again and again, then `chk_wait_cfirm`: HTTP 408 means still waiting, pause 800 ms. An answer with `ntk` or code `-20` and new addresses means that the QR code has changed. Code 18012 when asking for a code is a limit, with `time_left` in ms.
  - Confirmed once there is the cookie `zpw_sek`.
  - `GET .../api/login/getLoginInfo`, tag `getlogininfo`, body `imei, computer_name, language, ts`. Result: `uid, zpw_enk, zpw_ws, zpw_service_map_v3, send2me_id`.
- [ ] **Step 3:** Write `realtime.md`: address `<zpw_ws>/?zpw_ver=690&zpw_type=23&t=<ms>` (the `/` is required); frame `u8 version=1, u16 cmd little-endian, u8 subCmd, JSON`; the four `encrypt` types 0–3; the key is in frame `cmd 1`; the queues are in `data.qCmds` and `data.ctrl_qCmds`; pulling with `{first, reqId, lastId, preIds}`; heartbeat `cmd 2, sub 1`, 90 seconds by default, the server may suggest another, kept within 30–150 seconds. Commands: 501/521 new messages of one person/groups, 510/511 pulling, 502/522 status.
- [ ] **Step 4:** Write `conversations.md`: `GET friend /api/social/friend/getfriends` with `incInvalid 1, page 1, count 20000, avatar_size 160, actiontime 0, imei`; `GET group /api/group/getlg/v4` returns `gridVerMap`; `POST group /api/group/getmg-v2` with `gridVerMap` as JSON text with all values 0, returns `gridInfoMap` and `removedsGroup`; `GET conversation /api/preloadconvers/get-last-msgs`; `GET group /api/group/history` with `grid, count`.
- [ ] **Step 5:** Write `messages.md`: `POST chat /api/message/sms` with `toid, message, clientId, imei, ttl: 0`; `POST group /api/group/sendmsg` with `grid, message, clientId, imei, visibility: 0`; fields of incoming messages `msgId, cliMsgId, uidFrom, idTo, dName, ts, msgType, content`; `uidFrom` being `"0"` or our own id means outgoing; group messages are in `groupMsgs` and their `idTo` is the group; text is `webchat`. Write down the rules for duplicates as in Task 6.
- [ ] **Step 6:** Invent sample data for each answer, with made-up ids such as `1000001`. Run `grep -rE "zpw_sek=|[0-9]{15,}" docs/protocol`, expected: nothing.
- [ ] **Step 7:** Commit `docs: describe the login and messaging protocol`.

---

### Task 2: `im-crypto`

**Files:** Create `crates/im-crypto/src/{lib,request,session,frame}.rs`; Test `crates/im-crypto/tests/vectors.rs`

**Interfaces:**
- Produces:

```rust
pub struct RequestCipher;                         // for requests before signing in
impl RequestCipher {
    pub fn new(api_type: u32, device_id: &str, first_launch_ms: i64, ext: &str) -> Self;
    pub fn random_ext() -> String;                // 12 hex characters from a CSPRNG
    pub fn zcid(&self) -> &str;
    pub fn seal(&self, json: &str) -> String;
    pub fn open(&self, data_b64: &str) -> Result<Vec<u8>, CryptoError>;
}
pub fn sign(tag: &str, params: &BTreeMap<String, String>) -> String;
pub struct SessionKey(/* Zeroizing, 16 or 32 bytes */);
impl SessionKey {
    pub fn from_base64(s: &str) -> Result<Self, CryptoError>;
    pub fn seal(&self, plain: &[u8]) -> String;
    pub fn open(&self, data_b64: &str) -> Result<Vec<u8>, CryptoError>;
}
pub fn open_frame(key: Option<&[u8]>, encrypt: u8, data: &str) -> Result<Vec<u8>, CryptoError>;
pub const MAX_INFLATED: usize = 16 * 1024 * 1024;
```

- [ ] **Step 1:** Write `vectors.rs`. The values below were computed independently with OpenSSL and hashlib:

```rust
let c = RequestCipher::new(23, "device-0001", 1766700000000, "0a1b2c3d4e");
assert_eq!(c.zcid(), "41E17AEBD881E206712820F0A19C3FFD64C69DB94988BFDB8152E18A3397B4EB");
assert_eq!(c.seal(r#"{"language":"vi"}"#), "ZC2IrGVGiwqMc8IK0HWz6rZiYYSTwSmTVudylnmh3kQ=");
// sign("getserverinfo", {imei: "device-0001", type: "23", client_version: "690", computer_name: "PC"})
assert_eq!(sig, "1d1b829141921b031167bcac98db7fb4");
let k = SessionKey::from_base64("AAECAwQFBgcICQoLDA0ODw==").unwrap();
assert_eq!(k.seal(r#"{"message":"Xin chào"}"#.as_bytes()), "jGs09498lMxCKa3/4Lc+6uRI2Ey+uDuC+wG//N/oyIk=");
```

  Also: `open_reverses_seal`, `wrong_key_is_error_not_panic`, `session_key_rejects_15_bytes`, `debug_output_hides_key`, `frame_types_0_to_3_round_trip`, `frame_accepts_gzip_zlib_and_raw_deflate`, `frame_with_flipped_bit_is_rejected`, `inflate_bomb_stops_at_limit`, `encrypted_frame_without_key_is_error`.
- [ ] **Step 2:** Run `cargo test -p im-crypto`, expected FAIL.
- [ ] **Step 3:** Write the module after `docs/protocol/envelope.md`. Frames of type 2 and 3: `iv(16) | aad(16) | ciphertext and tag`, AES-GCM with an IV of 16 bytes.
- [ ] **Step 4:** Run again, expected PASS. Commit `feat(crypto): add request, session and frame ciphers`.

---

### Task 3: `im-transport`

**Files:** Create `crates/im-transport/src/{lib,http,hosts,frame,socket,backoff,session}.rs`; Test `crates/im-transport/tests/{hosts,http,socket}.rs`

**Interfaces:**
- Consumes: `open_frame`, `SessionKey`.
- Produces:

```rust
pub struct Credentials { /* cookies, wiped when dropped */ }
impl Credentials { pub fn absorb(&mut self, headers: &HeaderMap); pub fn has(&self, name: &str) -> bool; }
pub struct HttpClient;                            // shared, without a cookie store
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
// session.rs: in layer 1, so that chat, contacts and auth share it without calling each other
pub struct SessionProfile { pub api_type: u32, pub api_version: u32, pub user_agent: String, pub computer_name: String }
pub struct DeviceIdentity { pub device_id: String, pub first_launch_ms: i64 }   // UUID v4 + "-" + md5(user_agent)
pub struct Endpoints { pub auth: Url, pub sockets: Vec<Url>, pub services: HashMap<String, Vec<Url>> }
pub struct AuthorizedSession { pub remote_uid: String, pub display_name: String, pub key: SessionKey,
    pub credentials: Credentials, pub endpoints: Endpoints, pub identity: DeviceIdentity, pub profile: SessionProfile }
pub struct Backoff;   // 1 second, doubling, at most 30 seconds; next(unit: f64) -> Duration
```

- [ ] **Step 1:** Write `hosts.rs` for `fn is_trusted(&Url) -> bool`: accepts `https://a.chat.zalo.me/x`, `https://zalo.me`; refuses `http://zalo.me`, `https://evilzalo.me`, `https://zalo.me.evil.com`, `https://u@zalo.me`, `https://1.2.3.4`, ports other than 443.
- [ ] **Step 2:** Write `http.rs` and `socket.rs` with a local server: `credentials_are_sent_only_when_passed`, `two_credentials_never_mix` (200 requests in turn), `redirect_to_untrusted_host_is_blocked`, `timeout_after_body_sent_reports_sent_true`, `connect_refused_reports_offline`, `frame_header_is_little_endian` (510 becomes `01 fe 01 01`), `key_from_first_frame_decrypts_later_frames`, `new_connection_does_not_reuse_old_key`, `short_or_non_json_frame_is_skipped_not_fatal`.
- [ ] **Step 3:** Run, expected FAIL.
- [ ] **Step 4:** Write the module. The feature `test-support` allows loopback addresses; the release does not enable it. Wait 15 seconds for a connection and 20 seconds for an answer.
- [ ] **Step 5:** Run again, expected PASS. Commit `feat(transport): add HTTP and WebSocket clients without shared state`.

---

### Task 4: `im-store`

**Files:** Create `crates/im-store/src/{lib,schema,messages,conversations,cursors}.rs`; Test `crates/im-store/tests/*.rs`

**Interfaces:**
- Produces:

```rust
pub struct DbKey(/* 32 bytes, Zeroizing */);
pub struct Store;                                 // cheap to clone; every write goes through one thread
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

- [ ] **Step 1:** Write tests:
  - Encryption: `file_has_no_plaintext` (looks for the written text in `.db` and `-wal`), `wrong_key_returns_wrong_key_and_leaves_file_unchanged`.
  - Duplicates: `same_server_id_twice_is_one_row`, `echo_merges_into_outgoing_row`, `echo_before_http_reply_merges`, `same_text_same_time_different_ids_are_two_rows`, `same_server_id_in_two_conversations_are_two_rows`.
  - Order: `window_orders_by_time_then_id`, `window_pages_without_gap_or_overlap` (10,000 messages, pages of 50).
  - Unread: `live_incoming_increments_unread`, `outgoing_and_duplicates_do_not`, `mark_read_clears`.
  - Cursors: `cursor_and_messages_commit_together` (an error within the transaction saves nothing).
  - Search: `search_ignores_accents` (`"duong"` finds `"Đường"`), `search_handles_quotes_and_operators` (`"a" OR *`).
  - Schema: `newer_schema_is_refused`, `migrates_from_v1_fixture`.
- [ ] **Step 2:** Run, expected FAIL.
- [ ] **Step 3:** Write the module with `rusqlite` and `bundled-sqlcipher-vendored-openssl`. WAL, `synchronous = NORMAL`, a cache of 4 MB for writing and 2 MB for reading. The schema's version is in `user_version`. The search column holds text without accents, in lower case, with `đ` as `d`.
- [ ] **Step 4:** Run again, expected PASS. Add a measurement: writing 10,000 messages in batches of 500 takes less than 2 seconds in release.
- [ ] **Step 5:** Commit `feat(store): add encrypted message store`.

---

### Task 5: `im-auth`

**Files:** Create `crates/im-auth/src/{lib,qr,vault,secrets}.rs`; Test `crates/im-auth/tests/{qr,vault}.rs`

**Interfaces:**
- Consumes: `RequestCipher`, `sign`, `HttpClient`, `DbKey`, and `SessionProfile`, `DeviceIdentity`, `AuthorizedSession` of `im-transport`.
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

- [ ] **Step 1:** Write `qr.rs` with the fake server: `happy_path_emits_states_in_order`, `rotated_qr_emits_new_image`, `http_408_keeps_waiting`, `limited_reports_seconds` (`time_left 45000` becomes 45), `declined_on_phone_is_expired`, `cancel_stops_polling` (no request after cancelling), `two_logins_in_parallel_have_different_device_ids_and_cookies`.
- [ ] **Step 2:** Write `vault.rs` with a `SecretStore` in memory: `round_trip`, `session_file_has_no_plaintext`, `accounts_use_different_keys`, `missing_key_is_error_and_file_is_kept`, `denied_keychain_is_error_and_file_is_kept`, `interrupted_write_keeps_previous_session`, `delete_removes_file_and_key`.
- [ ] **Step 3:** Run, expected FAIL.
- [ ] **Step 4:** Write the module. `session.bin` is encrypted with XChaCha20-Poly1305, written to a temporary file and renamed. The real `SecretStore` uses `keyring`; on Linux without Secret Service it uses a file with mode `0600` and returns the flag `weak_protection`, so that the interface can say so.
- [ ] **Step 5:** Run again, expected PASS. Commit `feat(auth): add QR login, device identity and session vault`.

---

### Task 6: `im-contacts` and `im-chat`

**Files:** Create `crates/im-contacts/src/lib.rs`, `crates/im-chat/src/{lib,parse,send,preload}.rs`; Test `crates/im-chat/tests/*.rs`, `crates/im-contacts/tests/directory.rs`

**Interfaces:**
- Consumes: `AuthorizedSession`, `HttpClient` (`im-transport`), `Store`, `IncomingMessage` (`im-store`).
- Produces:

```rust
// im-contacts: only the names that the conversation list needs
pub async fn fetch_directory(http: &HttpClient, s: &AuthorizedSession) -> Result<Vec<(ConversationId, String)>, ErrorCode>;
// im-chat
pub fn parse_messages(data: &Value, self_uid: &str, live: bool) -> Vec<IncomingMessage>;
pub async fn preload(http: &HttpClient, s: &AuthorizedSession) -> Result<Vec<IncomingMessage>, ErrorCode>;
pub async fn group_history(http: &HttpClient, s: &AuthorizedSession, group: &str, count: u32) -> Result<Vec<IncomingMessage>, ErrorCode>;
pub enum SendOutcome { Accepted { server_id: Option<String> }, Rejected(ErrorCode), Uncertain }
pub async fn send_text(http: &HttpClient, s: &AuthorizedSession, to: &ConversationId, client_id: u64, text: &str) -> SendOutcome;
pub struct ClientIds;   // next() -> u64: the current time in ms, always growing
```

- [ ] **Step 1:** Write parsing tests from the samples: `direct_incoming_and_outgoing`, `group_uses_group_id_not_sender`, `numeric_and_string_ids_are_equal`, `zero_or_missing_id_is_skipped`, `unknown_type_becomes_unsupported_with_raw`, `e2ee_message_is_unsupported`, `one_bad_item_does_not_drop_the_rest`.
- [ ] **Step 2:** Write sending tests: `direct_and_group_use_their_own_endpoint_and_fields`, `accepted_returns_server_id`, `nonzero_error_is_rejected`, `code_600_is_session_expired`, `timeout_after_send_is_uncertain`, `refused_connection_is_rejected_network`, `empty_or_blank_text_is_rejected_without_request`, `client_ids_strictly_increase` (10,000 ids on 4 threads).
- [ ] **Step 3:** Write directory tests: `merges_friends_and_groups`, `removed_groups_are_dropped`, `friend_failure_still_returns_groups`.
- [ ] **Step 4:** Run, expected FAIL. Write both modules after `docs/protocol/`. Unsupported messages and end-to-end encrypted ones get a line of their own in place of their content.
- [ ] **Step 5:** Run again, expected PASS. Commit `feat(chat): parse, preload and send text messages`.

---

### Task 7: The realtime loop

**Files:** Create `crates/im-chat/src/realtime.rs`; Test `crates/im-chat/tests/realtime.rs`

**Interfaces:**
- Produces:

```rust
pub enum LinkState { Connecting, Online, Offline { retry_at_ms: i64 }, Expired }
pub enum RealtimeEvent { Link(LinkState), Stored(Vec<ConversationId>) }
pub async fn run(session: Arc<AuthorizedSession>, store: Store, events: mpsc::Sender<RealtimeEvent>, cancel: CancellationToken);
```

- [ ] **Step 1:** Write tests with a fake WebSocket server and tokio's paused clock: `pulls_only_queues_listed_by_server`, `follows_pages_until_done`, `stops_when_cursor_does_not_move`, `resumes_from_saved_cursor_after_restart`, `duplicate_push_and_pull_store_once`, `reconnects_with_backoff_1_2_4_up_to_30`, `backoff_resets_after_10s_online`, `code_600_ends_with_expired_and_no_retry`, `silent_socket_reconnects_after_75s`, `wall_clock_jump_reconnects_immediately` (off by more than 15 seconds), `heartbeat_interval_is_clamped` (180000 ms becomes 150 seconds, 10 seconds become 30), `cancel_ends_within_1s`.
- [ ] **Step 2:** Run, expected FAIL.
- [ ] **Step 3:** Write `run`. Messages and cursor are written with a single call of `Store::apply`. At most 150 pages for each queue and connection. The event channel holds 64; when it is full the loop waits, because the data is in the database already.
- [ ] **Step 4:** Run again, expected PASS. Commit `feat(chat): keep messages in sync over WebSocket`.

---

### Task 8: `AccountSession` and several accounts

**Files:** Create `crates/im-engine/src/{accounts,session,login,commands}.rs`, `crates/im-testserver/**`; Modify `crates/im-engine/src/lib.rs`, `tools/check_deps.py` (`im-testserver` only as a dev-dependency); Test `crates/im-engine/tests/{two_accounts,lifecycle,sending}.rs`

**Interfaces:**
- Produces:

```rust
pub struct EngineConfig { pub data_dir: PathBuf, pub auth_url: Url, pub profile: SessionProfile, pub secrets: Arc<dyn SecretStore> }
pub enum AccountStatus { Connecting, Online, Offline, Expired }
pub struct AccountInfo { pub id: AccountId, pub display_name: String, pub status: AccountStatus, pub unread: u32 }
impl Engine {
    pub fn new(config: EngineConfig, waker: Arc<dyn Waker>) -> Result<Engine, ErrorCode>;   // restores every saved account
    pub fn account_infos(&self) -> Vec<AccountInfo>;
    pub fn start_login(&self) -> LoginId;
    pub fn login_state(&self, id: LoginId) -> LoginState;
    pub fn cancel_login(&self, id: LoginId);
    pub fn send_text(&self, account: &AccountId, conv: &ConversationId, text: String) -> RequestId;
    pub fn retry_send(&self, account: &AccountId, local_id: i64) -> RequestId;
    pub fn mark_read(&self, account: &AccountId, conv: &ConversationId) -> RequestId;
    pub fn sign_out(&self, account: &AccountId) -> RequestId;        // keeps the history
    pub fn delete_data(&self, account: &AccountId) -> RequestId;
    pub async fn shutdown(self);
}
// Change gains: Login(LoginId)
```

- [ ] **Step 1:** Write `im-testserver`: it serves every address of Task 1 for several invented users, records the cookies of each request, and has the functions `push(user, message)`, `expire(user)`, `drop_socket(user)`, `delay_reply(user, Duration)`.
- [ ] **Step 2:** Write `two_accounts.rs`, the test that the design requires:

```rust
// A and B are online; each receives 500 messages and sends 50, in turn
assert!(server.requests().iter().all(|r| r.cookie_user == r.payload_user));
assert_eq!(store_message_count(a), 550); assert_eq!(store_message_count(b), 550);
assert!(!db_contains_sender(a, "only in B"));
// A signs out while B is receiving
assert_eq!(server.connection_count(b), 1);          // B did not reconnect once
assert_eq!(store_message_count(b), expected_b);
```

- [ ] **Step 3:** Write `lifecycle.rs`: `restores_accounts_without_qr`, `scanning_a_known_account_reuses_its_history`, `cancelled_login_leaves_no_files`, `expired_account_keeps_history_and_can_relogin`, `sign_out_keeps_database`, `delete_data_removes_folder_and_keys`, `one_corrupt_account_does_not_block_others`, `background_account_holds_no_message_window`, `late_result_after_sign_out_is_ignored`.
- [ ] **Step 4:** Write `sending.rs`: `message_is_visible_before_reply`, `states_follow_outcome` (Sent, Failed, Uncertain), `uncertain_becomes_sent_when_echo_arrives`, `nothing_is_resent_automatically`, `sending_rows_become_uncertain_after_restart`.
- [ ] **Step 5:** Run, expected FAIL.
- [ ] **Step 6:** Write the files. Every `AccountSession` has one `CancellationToken` and one `TaskTracker`; signing out means cancelling, waiting for the tasks (at most 5 seconds), closing the `Store`, then wiping the secrets. `accounts.json` only holds `AccountId`, the display name and the order. `AccountId` is tied to the Zalo id by a hash with a salt of this computer.
- [ ] **Step 7:** Run again, expected PASS; run `two_accounts` 20 times in a row to catch timing errors. Commit `feat(engine): run independent account sessions`.

---

### Task 9: The screens for signing in and messaging

**Files:** Modify `crates/im-bridge/src/lib.rs`, `app/core/*`, `app/models/*`, `app/ui/*`; Create `app/ui/{Login,Composer,AccountStatus}.qml`, `app/models/LoginController.{h,cpp}`; Test `app/tests/{tst_login,tst_composer}.cpp`

**Interfaces:**
- Consumes: the API of Task 8.
- Produces: `LoginController` with `state`, `qrImage`, `scannedName`, `secondsLeft`, `start()`, `cancel()`; `CoreClient::sendText(account, conversationKey, text)`.

- [ ] **Step 1:** Draw mock-ups of both screens (signing in, messaging), light and dark, for the user to approve. Only go on once they are approved.
- [ ] **Step 2:** Write tests: `qrStateDrivesScreen`, `expiredOffersNewCode`, `enterSendsShiftEnterAddsLine`, `enterDuringImeCompositionDoesNotSend`, `draftIsKeptPerConversation`, `failedMessageOffersRetry`, `uncertainMessageAsksBeforeRetry`, `sendIsDisabledWhenExpired`.
- [ ] **Step 3:** Run, expected FAIL. Write the code.
- [ ] **Step 4:** Say exactly these things (the wording is in the language files now):
  - Before signing in: this is an unofficial application, Zalo may restrict accounts that use other applications, and Zalo PC will be signed out of this account.
  - When the session has ended: scan the code again to go on, the history is kept.
  - When it is unclear whether a message was sent: check on the phone before sending it again.
- [ ] **Step 5:** Run the tests, expected PASS. Take pictures of both screens, light and dark. Commit `feat(app): add login and messaging screens`.

---

### Task 10: Trying it for real and settling the figures

**Files:** Create `docs/testing/live-m1.md`; Modify `docs/performance/baseline.md`, `docs/protocol/*` (how sure each item is)

- [ ] **Step 1:** Write the test `logs_contain_no_secrets`: run the two-account scenario with the most detailed log, look for known cookies, keys, device ids and message contents; expected: none.
- [ ] **Step 2:** Run `tools/check.sh` and the benchmark with a database of 1,000 conversations and one more account in the background. Expected: within the budget, and the account in the background takes ≤ 10 MB.
- [ ] **Step 3:** The user goes through `live-m1.md` with a spare account: scan the code; receive and send with one person and in a group; switch the network off and on; let the computer sleep; restart without scanning; send from the phone and see it here; type Vietnamese quickly. Record for each whether it passed.
- [ ] **Step 4:** If something differs from the protocol documents, correct the document first, add an anonymous sample, write a test that shows it, and only then change the code.
- [ ] **Step 5:** Commit `docs: record live verification for milestone 1`.

## Milestone 1 is done when

`tools/check.sh` is green, every step of `live-m1.md` has passed with a real account, and the two-account test passes 20 times in a row.
