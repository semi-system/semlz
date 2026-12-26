# Semlz cột mốc 0: Nền móng. Implementation Plan

**Goal:** Một cửa sổ Qt chạy trên lõi Rust, hiển thị dữ liệu giả qua lớp nối có kiểu, kèm luật phụ thuộc và bộ đo hiệu năng.

**Architecture:** Cargo workspace chứa các module `im-*`; `im-bridge` dùng `cxx` để lộ `im-engine` cho C++; CMake gọi Cargo qua Corrosion. Lõi đánh dấu đối tượng đã đổi và đánh thức giao diện một lần; giao diện tự lấy bản mới nhất.

**Tech Stack:** Rust 1.99.1, C++20, Qt 6.10.2 (Core, Gui, Qml, Quick, QuickControls2, Test), CMake 4.2, Ninja, Corrosion 0.6.1, cxx 1.0.206, Python 3 cho script kiểm tra.

**Spec:** `docs/specs/2026-12-26-semlz-client-design.md`

## Global Constraints

- Mã nguồn ở `D:\Windows\Desktop\code\Zaloz` (`/mnt/d/Windows/Desktop/code/Zaloz` trong WSL). Mọi lệnh chạy trong WSL, từ gốc kho.
- Thư mục build ở WSL: `CARGO_TARGET_DIR=$HOME/build/semlz/cargo`, CMake ở `$HOME/build/semlz/cmake`. Không build trên `/mnt/d` vì chậm.
- Đĩa WSL còn 14 GB: profile dev đặt `debug = "line-tables-only"`; tổng thư mục build không quá 6 GB.
- Tên "Semlz" chỉ khai báo ở `branding.cmake`. Module dùng tiền tố `im-`.
- Không module nào dưới `im-bridge` biết đến Qt. Không JSON qua lớp nối.
- Không Qt WebEngine, WebView hay module Qt chỉ có giấy phép GPL.
- Mã, tên và chú thích bằng tiếng Anh; chữ người dùng nhìn thấy bằng tiếng Việt.
- Không chép mã từ ctdozlite hay zalux-r.
- Các bộ kiểm thử độc lập chạy song song trong `tools/check.sh`; mỗi script đo xong trong khoảng một phút.

## Review Focus

- Hàng nghìn thay đổi dồn dập trước khi giao diện kịp đọc: chỉ một lần đánh thức, bộ nhớ không tăng (Task 2).
- Rust panic trong một lệnh: ứng dụng báo lỗi, không sập (Task 3).
- Tên có dấu, emoji và chuỗi rỗng đi qua lớp nối nguyên vẹn (Task 3).
- Danh sách đổi khi người dùng đang cuộn: giữ vị trí cuộn, không dựng lại toàn bộ (Task 4).
- Đóng cửa sổ khi lõi còn đánh thức giao diện: không truy cập đối tượng đã hủy (Task 3).

## Cấu trúc tệp

```text
Cargo.toml                       workspace, phiên bản phụ thuộc, profile
branding.cmake                   APP_NAME, APP_ID
CMakeLists.txt, CMakePresets.json
crates/im-model/src/{lib,account,conversation,message,error}.rs
crates/im-engine/src/{lib,changes,demo}.rs
crates/im-bridge/src/lib.rs
app/main.cpp
app/core/{CoreClient.h,CoreClient.cpp}
app/models/{ConversationModel,MessageModel}.{h,cpp}
app/ui/{Main,ConversationList,MessageList}.qml
app/tests/{tst_bridge,tst_models}.cpp
bench/{measure.py,budgets.json}
tools/{setup-wsl.sh,check_deps.py,test_check_deps.py,check.sh,check_package.py}
.github/workflows/build.yml
```

---

### Task 1: Workspace, kiểu dữ liệu và luật phụ thuộc

**Files:**
- Create: `tools/setup-wsl.sh`, `.gitignore`, `Cargo.toml`, `branding.cmake`, `crates/im-model/**`, `tools/check_deps.py`
- Test: `tools/test_check_deps.py`, `crates/im-model/tests/ids.rs`

**Interfaces:**
- Produces, trong `im-model`:

```rust
pub struct AccountId([u8; 16]);            // Display/FromStr: 32 ký tự hex thường
impl AccountId { pub fn random() -> Self; }
pub enum ConversationKind { Direct, Group }
pub struct ConversationId { pub kind: ConversationKind, pub remote_id: String }
pub struct ConversationSummary {
    pub id: ConversationId, pub title: String, pub preview: String,
    pub last_ts_ms: i64, pub unread: u32,
}
pub enum MessageState { Sending, Sent, Failed, Uncertain }
pub enum MessageKind { Text, Unsupported }
pub struct MessageRow {
    pub local_id: i64, pub server_id: Option<String>, pub client_id: Option<u64>,
    pub sender_id: String, pub sender_name: String, pub body: String,
    pub kind: MessageKind, pub ts_ms: i64, pub outgoing: bool, pub state: MessageState,
}
pub enum ErrorCode { Internal, Network, Timeout, SessionExpired, RateLimited, Rejected, NotFound }
```

Tất cả kiểu trên có `Clone, Debug, PartialEq`. `AccountId` và `ConversationId` thêm `Eq, Hash, Ord`.

- [ ] **Step 1:** Viết `tools/setup-wsl.sh`, chạy lại nhiều lần được, cài bằng `apt-get`: `cmake ninja-build qt6-base-dev qt6-declarative-dev qt6-declarative-dev-tools qml6-module-qtquick qml6-module-qtquick-controls qml6-module-qtquick-layouts qml6-module-qtquick-window qt6-wayland fcitx5-frontend-qt6 xvfb fonts-noto-core`. Chạy, rồi `cmake --version` in 4.2.x và `qmake6 -query QT_VERSION` in 6.10.2.
- [ ] **Step 2:** `git init -b main`; `.gitignore` gồm `target/`, `build/`, `*.db`, `session.bin`, `.env`.
- [ ] **Step 3:** Viết kiểm thử `ids.rs`: `account_id_round_trips_through_hex`, `account_id_rejects_wrong_length` (`"abc"` trả `Err`), `random_ids_differ`, `same_remote_id_in_direct_and_group_are_distinct`.
- [ ] **Step 4:** Chạy `cargo test -p im-model`. Kỳ vọng: không biên dịch được vì thiếu kiểu.
- [ ] **Step 5:** Viết `im-model`. Chạy lại, kỳ vọng PASS.
- [ ] **Step 6:** Viết `tools/test_check_deps.py` (unittest) cho hàm `violations(edges: list[tuple[str, str]]) -> list[str]`:

```python
self.assertEqual(violations([("im-chat", "im-store")]), [])
self.assertEqual(violations([("im-engine", "im-chat")]), [])
self.assertIn("im-chat -> im-contacts", violations([("im-chat", "im-contacts")])[0])
self.assertIn("im-store -> im-chat", violations([("im-store", "im-chat")])[0])
self.assertIn("im-engine -> cxx", violations([("im-engine", "cxx")])[0])
self.assertIn("im-new", violations([("im-new", "im-model")])[0])   # module chưa xếp tầng
```

- [ ] **Step 7:** Viết `tools/check_deps.py`, đọc `cargo metadata --format-version 1 --no-deps`. Tầng: 0 `model, crypto`; 1 `transport, store, codec`; 2 `auth, chat, contacts, sync, media, call`; 3 `engine`; 4 `bridge`. Chỉ được phụ thuộc tầng thấp hơn; ngoại lệ duy nhất là `im-crypto → im-model`. `cxx` chỉ dành cho `im-bridge`. Bỏ qua dev-dependencies. Mã thoát 1 khi có vi phạm.
- [ ] **Step 8:** Chạy `python3 -m unittest discover tools && python3 tools/check_deps.py`. Kỳ vọng: `OK`, mã thoát 0.
- [ ] **Step 9:** Commit `chore: add workspace, core types and dependency rules`.

---

### Task 2: Lõi điều phối và gom thay đổi

**Files:**
- Create: `crates/im-engine/src/{lib,changes,demo}.rs`
- Test: `crates/im-engine/tests/{changes,demo}.rs`

**Interfaces:**
- Consumes: kiểu của Task 1.
- Produces:

```rust
pub trait Waker: Send + Sync { fn wake(&self); }
pub type RequestId = u64;
pub enum Change {
    Accounts,
    Conversations(AccountId),
    Messages(AccountId, ConversationId),
    CommandDone { request: RequestId, result: Result<(), ErrorCode> },
}
pub struct ChangeSet { /* ... */ }
impl ChangeSet {
    pub fn new(waker: Arc<dyn Waker>) -> Self;
    pub fn mark(&self, change: Change);
    pub fn take(&self) -> Vec<Change>;
}
pub struct Engine;
impl Engine {
    pub fn demo(waker: Arc<dyn Waker>, conversations: usize, messages: usize) -> Engine;
    pub fn accounts(&self) -> Vec<AccountId>;
    pub fn conversations(&self, account: &AccountId) -> Arc<Vec<ConversationSummary>>;
    pub fn open_conversation(&self, account: &AccountId, id: &ConversationId) -> RequestId;
    pub fn load_older(&self, account: &AccountId, id: &ConversationId) -> RequestId;
    pub fn message_window(&self, account: &AccountId, id: &ConversationId) -> Arc<Vec<MessageRow>>;
    pub fn take_changes(&self) -> Vec<Change>;
}
pub const WINDOW_MAX: usize = 200;
```

- [ ] **Step 1:** Viết `tests/changes.rs` với một `Waker` đếm số lần gọi:

```rust
#[test] fn burst_wakes_once_and_keeps_one_entry_per_object() {
    // đánh dấu Conversations(a) 10_000 lần
    assert_eq!(waker.count(), 1);
    assert_eq!(set.take(), vec![Change::Conversations(a)]);
}
#[test] fn wakes_again_after_take()                      // count == 2
#[test] fn different_accounts_are_not_merged()           // take().len() == 2
#[test] fn every_command_result_is_delivered_in_order()  // 3 CommandDone, đúng thứ tự
#[test] fn mark_during_take_is_never_lost()              // 4 luồng, mỗi luồng đánh dấu 1_000 đối tượng khác nhau
```

- [ ] **Step 2:** Chạy `cargo test -p im-engine --test changes`. Kỳ vọng: FAIL vì thiếu `ChangeSet`.
- [ ] **Step 3:** Viết `ChangeSet`: một `Mutex` giữ tập đối tượng theo thứ tự thêm vào, danh sách kết quả lệnh và cờ `awake`. Gọi `wake()` sau khi nhả khóa, chỉ khi `awake` chuyển từ sai sang đúng; `take()` đặt lại cờ trong cùng khóa.
- [ ] **Step 4:** Chạy lại, kỳ vọng PASS.
- [ ] **Step 5:** Viết `tests/demo.rs`: `demo_data_is_deterministic` (hai engine cho cùng danh sách), `open_returns_newest_page` (50 tin, thời gian tăng dần), `load_older_never_exceeds_window` (gọi 10 lần, độ dài ≤ 200), `load_older_reaches_first_message`, `unknown_account_returns_empty`.
- [ ] **Step 6:** Viết `demo.rs` và `Engine`. Sinh dữ liệu theo chỉ số, không giữ sẵn mọi tin. Cửa sổ vượt 200 thì bỏ bớt ở đầu mới nhất.
- [ ] **Step 7:** Chạy `cargo test -p im-engine`, kỳ vọng PASS. Commit `feat(engine): coalesce changes and serve demo data`.

---

### Task 3: Lớp nối Rust và C++

**Files:**
- Create: `crates/im-bridge/{Cargo.toml,src/lib.rs}`, `CMakeLists.txt`, `CMakePresets.json`, `app/core/CoreClient.{h,cpp}`
- Test: `app/tests/tst_bridge.cpp`

**Interfaces:**
- Consumes: `Engine`, `Change`, `Waker`.
- Produces, namespace C++ `im::ffi`: struct dùng chung `ConversationItem`, `MessageItem`, `ChangeItem`; mã tài khoản đi qua dưới dạng chuỗi hex. Produces cho C++:

```cpp
class CoreClient : public QObject {
    Q_OBJECT
public:
    static std::unique_ptr<CoreClient> demo(int conversations, int messages);
    QStringList accounts() const;
    std::vector<im::ffi::ConversationItem> conversations(const QString& account) const;
    std::vector<im::ffi::MessageItem> messageWindow(const QString& account, const QString& conversationKey) const;
    quint64 openConversation(const QString& account, const QString& conversationKey);
    quint64 loadOlder(const QString& account, const QString& conversationKey);
signals:
    void accountsChanged();
    void conversationsChanged(const QString& account);
    void messagesChanged(const QString& account, const QString& conversationKey);
    void commandDone(quint64 request, int errorCode);   // 0 là thành công
};
```

`conversationKey` là `"d:<id>"` cho hội thoại riêng và `"g:<id>"` cho nhóm.

- [ ] **Step 1:** Viết `tst_bridge.cpp` bằng Qt Test: `returnsDemoConversations` (1.000 mục), `unicodeSurvives` (`"Nguyễn Đức 👨‍👩‍👧"` và chuỗi rỗng), `openEmitsMessagesChanged` (`QSignalSpy` trong 1 giây), `signalsArriveOnGuiThread`, `panicBecomesErrorCode` (hàm chỉ có khi bật feature `test-hooks`, trả mã `Internal`, sau đó lệnh kế tiếp vẫn chạy), `destroyWhileWaking` (100 lần tạo rồi hủy trong khi luồng khác đánh dấu thay đổi).
- [ ] **Step 2:** Viết CMake: lấy Corrosion `v0.6.1` qua `FetchContent`, `corrosion_import_crate`, `corrosion_add_cxxbridge`; preset `dev`, `release`, `asan`. Ghim `cxx = "=1.0.206"`.
- [ ] **Step 3:** Chạy `cmake --preset dev && cmake --build --preset dev`. Kỳ vọng: lỗi liên kết vì chưa có `CoreClient`.
- [ ] **Step 4:** Viết `im-bridge`. Mọi hàm lộ ra bọc `std::panic::catch_unwind`; panic thành `ErrorCode::Internal`, nhật ký chỉ ghi vị trí. Đối tượng đánh thức phía C++ giữ cờ nguyên tử "còn sống" dùng chung, và gửi về luồng giao diện bằng `QMetaObject::invokeMethod(..., Qt::QueuedConnection)`.
- [ ] **Step 5:** Viết `CoreClient`: khi được đánh thức thì gọi `take_changes()` một lần rồi phát tín hiệu.
- [ ] **Step 6:** Chạy `ctest --preset dev`, rồi `ctest --preset asan`. Kỳ vọng: PASS, AddressSanitizer không báo lỗi.
- [ ] **Step 7:** Commit `feat(bridge): expose the engine to Qt with typed values`.

---

### Task 4: Cửa sổ và hai danh sách ảo hóa

**Files:**
- Create: `app/main.cpp`, `app/models/*`, `app/ui/*.qml`
- Test: `app/tests/tst_models.cpp`

**Interfaces:**
- Consumes: `CoreClient`.
- Produces: `ConversationModel` (role `key, title, preview, timestamp, unread`) và `MessageModel` (role `localId, body, senderName, timestamp, outgoing, state, kind`), đều có thuộc tính `account`; `MessageModel` thêm `conversationKey` và `Q_INVOKABLE void loadOlder()`. Tham số dòng lệnh `--demo <hội thoại> <tin>`.

- [ ] **Step 1:** Viết `tst_models.cpp`, dùng `QAbstractItemModelTester` cho cả hai: `movedConversationEmitsMoveNotReset`, `changedPreviewEmitsDataChangedForOneRow`, `prependOlderEmitsInsertAtStart`, `switchConversationShowsOnlyNewRows`. Mỗi bài kiểm tra tín hiệu `modelReset` không phát, trừ khi đổi hội thoại.
- [ ] **Step 2:** Chạy, kỳ vọng FAIL.
- [ ] **Step 3:** Viết hai mô hình. So bản cũ và bản mới theo khóa để phát chèn, xóa, chuyển và sửa từng dòng.
- [ ] **Step 4:** Chạy lại, kỳ vọng PASS.
- [ ] **Step 5:** Viết QML bằng `qt_add_qml_module`, bật biên dịch trước. `ListView` đặt `reuseItems: true`; danh sách tin dùng `verticalLayoutDirection: ListView.BottomToTop`; cuộn gần đầu thì gọi `loadOlder()`. Ô nhập chữ là `TextArea`.
- [ ] **Step 6:** Chạy `xvfb-run semlz --demo 1000 10000 --screenshot out.png --quit-after 3000`, xem ảnh. Kỳ vọng: thấy cả hai danh sách, chữ có dấu đúng, không có cảnh báo QML.
- [ ] **Step 7:** Người dùng mở qua WSLg và gõ thử tiếng Việt bằng bộ gõ đang có. Ghi kết quả vào `docs/testing/ime.md`.
- [ ] **Step 8:** Commit `feat(app): show demo conversations in virtualized lists`.

---

### Task 5: Bộ đo hiệu năng và lệnh kiểm tra chung

**Files:**
- Create: `bench/measure.py`, `bench/budgets.json`, `tools/check.sh`, `tools/check_package.py`, `docs/performance/baseline.md`
- Modify: `app/main.cpp` (chế độ `--bench <tệp json>`)

**Interfaces:**
- Produces: `measure.py --binary <đường dẫn> --out <json>`; tệp kết quả có `private_mb_active`, `private_mb_hidden`, `startup_ms`, `switch_p95_ms`, `scroll_p95_frame_ms`, `idle_cpu_percent`.

- [ ] **Step 1:** Viết `budgets.json` theo mục 8 của bản thiết kế: `150, 60, 1000, 100, 16.7, 0.5`.
- [ ] **Step 2:** Viết kiểm thử cho hàm `compare(result, budgets) -> list[str]`: đúng ngân sách thì đạt, vượt 10% thì vẫn đạt, vượt 11% thì báo tên chỉ số, thiếu chỉ số thì báo lỗi.
- [ ] **Step 3:** Viết `--bench`: đo thời gian đến khung hình đầu có danh sách; chuyển 100 hội thoại; cuộn 10.000 tin và ghi thời gian từng khung bằng `QQuickWindow::frameSwapped`; ẩn cửa sổ và hủy cây QML; chờ 10 giây để đo CPU rảnh. Bộ nhớ đọc PSS từ `/proc/self/smaps_rollup`. Không gọi `malloc_trim` hay hàm ép nhả bộ nhớ.
- [ ] **Step 4:** Viết `check_package.py`: báo lỗi nếu thư mục gói có tệp khớp `*WebEngine*`, `*webkit*`, `*WebView2*`. Kiểm thử bằng thư mục tạm.
- [ ] **Step 5:** Viết `tools/check.sh`: chạy song song `cargo test --workspace`, `cargo clippy -- -D warnings`, `check_deps.py`, unittest Python và `ctest`; in kết quả từng phần, mã thoát khác 0 nếu có phần hỏng.
- [ ] **Step 6:** Đo bản `release` ba lần, ghi trung vị vào `baseline.md` kèm cấu hình máy và chế độ vẽ. Đo thêm với `QT_QUICK_BACKEND=software`.
- [ ] **Step 7:** Nếu khung rỗng đã vượt ngân sách, dừng lại và báo người dùng số đo cùng nguyên nhân trước khi đổi ngân sách.
- [ ] **Step 8:** Commit `test: add performance budgets and a single check command`.

---

### Task 6: Dựng trên ba hệ điều hành

**Files:**
- Create: `.github/workflows/build.yml`

- [ ] **Step 1:** Hỏi người dùng có đồng ý tạo kho GitHub không, tên gì, riêng tư hay công khai, và báo hạn mức phút Actions của tài khoản. Không đồng ý thì bỏ các bước còn lại và ghi "Windows và macOS chưa kiểm chứng" vào `baseline.md`.
- [ ] **Step 2:** Viết workflow, ma trận `ubuntu-latest`, `windows-latest` (MSVC), `macos-latest`: cài Qt 6.10.2, chạy kiểm thử, dựng `release`, gom thư viện bằng `windeployqt`/`macdeployqt`, chạy `check_package.py`, tải gói lên artifact. Bộ đo chỉ chặn trên Linux.
- [ ] **Step 3:** Đẩy mã, chờ cả ba công việc xanh. Kỳ vọng: ba artifact, mỗi gói ≤ 45 MB sau nén; vượt thì ghi lại và báo.
- [ ] **Step 4:** Người dùng chạy gói Windows với `--demo 1000 10000` và gõ thử bằng UniKey hoặc EVKey. Ghi vào `docs/testing/ime.md`.
- [ ] **Step 5:** Commit `ci: build and test on Linux, Windows and macOS`.

## Xong cột mốc 0 khi

`tools/check.sh` xanh, có số đo nền trong `baseline.md`, và ba gói chạy được (hoặc phần Windows/macOS được ghi rõ là hoãn).
