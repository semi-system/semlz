# Semlz milestone 0: foundation. Implementation Plan

**Goal:** A Qt window that runs on the Rust core and shows sample data through a typed bridge, with rules for dependencies and a performance benchmark.

**Architecture:** A Cargo workspace holds the modules `im-*`; `im-bridge` uses `cxx` to show `im-engine` to C++; CMake calls Cargo through Corrosion. The core marks what has changed and wakes the interface once; the interface fetches the latest version itself.

**Tech Stack:** Rust 1.99.1, C++20, Qt 6.10.2 (Core, Gui, Qml, Quick, QuickControls2, Test), CMake 4.2, Ninja, Corrosion 0.6.1, cxx 1.0.206, Python 3 for the checking scripts.

**Spec:** `docs/specs/2026-12-26-semlz-client-design.md`

## Global Constraints

- The source is at `D:\Windows\Desktop\code\Zaloz` (`/mnt/d/Windows/Desktop/code/Zaloz` in WSL). Every command runs in WSL, from the root of the repository.
- Build folders in WSL: `CARGO_TARGET_DIR=$HOME/build/semlz/cargo`, CMake in `$HOME/build/semlz/cmake`. Nothing is built on `/mnt/d`, which is slow.
- The WSL disk has 14 GB left: the dev profile sets `debug = "line-tables-only"`; all build folders together stay below 6 GB.
- The name "Semlz" is only declared in `branding.cmake`. Modules have the prefix `im-`.
- No module below `im-bridge` knows about Qt. No JSON goes through the bridge.
- No Qt WebEngine, WebView or Qt module that is only licensed under the GPL.
- Code, names and comments in English; what the user reads in Vietnamese. (Changed on 2026-12-27: texts are keys, with a JSON file for each language.)
- No code is copied from ctdozlite or zalux-r.
- Independent test suites run side by side in `tools/check.sh`; each measuring script finishes in about a minute.

## Review Focus

- Thousands of changes before the interface gets to read: one wake-up, and memory does not grow (Task 2).
- Rust panics within a command: the application reports an error and does not crash (Task 3).
- Names with accents, emoji and empty text pass through the bridge unharmed (Task 3).
- The list changes while the user scrolls: the position stays, and the list is not rebuilt (Task 4).
- The window closes while the core still wakes the interface: no destroyed object is touched (Task 3).

## Files

```text
Cargo.toml                       workspace, versions, profiles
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

### Task 1: Workspace, data types and dependency rules

**Files:**
- Create: `tools/setup-wsl.sh`, `.gitignore`, `Cargo.toml`, `branding.cmake`, `crates/im-model/**`, `tools/check_deps.py`
- Test: `tools/test_check_deps.py`, `crates/im-model/tests/ids.rs`

**Interfaces:**
- Produces, in `im-model`:

```rust
pub struct AccountId([u8; 16]);            // Display/FromStr: 32 lower-case hex characters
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

All of these have `Clone, Debug, PartialEq`. `AccountId` and `ConversationId` also have `Eq, Hash, Ord`.

- [ ] **Step 1:** Write `tools/setup-wsl.sh`, which can be run again and again and installs with `apt-get`: `cmake ninja-build qt6-base-dev qt6-declarative-dev qt6-declarative-dev-tools qml6-module-qtquick qml6-module-qtquick-controls qml6-module-qtquick-layouts qml6-module-qtquick-window qt6-wayland fcitx5-frontend-qt6 xvfb fonts-noto-core`. Run it; then `cmake --version` prints 4.2.x and `qmake6 -query QT_VERSION` prints 6.10.2.
- [ ] **Step 2:** `git init -b main`; `.gitignore` has `target/`, `build/`, `*.db`, `session.bin`, `.env`.
- [ ] **Step 3:** Write the tests in `ids.rs`: `account_id_round_trips_through_hex`, `account_id_rejects_wrong_length` (`"abc"` gives `Err`), `random_ids_differ`, `same_remote_id_in_direct_and_group_are_distinct`.
- [ ] **Step 4:** Run `cargo test -p im-model`. Expected: it does not compile, because the types are missing.
- [ ] **Step 5:** Write `im-model`. Run again, expected PASS.
- [ ] **Step 6:** Write `tools/test_check_deps.py` (unittest) for the function `violations(edges: list[tuple[str, str]]) -> list[str]`:

```python
self.assertEqual(violations([("im-chat", "im-store")]), [])
self.assertEqual(violations([("im-engine", "im-chat")]), [])
self.assertIn("im-chat -> im-contacts", violations([("im-chat", "im-contacts")])[0])
self.assertIn("im-store -> im-chat", violations([("im-store", "im-chat")])[0])
self.assertIn("im-engine -> cxx", violations([("im-engine", "cxx")])[0])
self.assertIn("im-new", violations([("im-new", "im-model")])[0])   # a module without a layer
```

- [ ] **Step 7:** Write `tools/check_deps.py`, which reads `cargo metadata --format-version 1 --no-deps`. Layers: 0 `model, crypto`; 1 `transport, store, codec`; 2 `auth, chat, contacts, sync, media, call`; 3 `engine`; 4 `bridge`. Only lower layers may be used; the one exception is `im-crypto → im-model`. `cxx` is for `im-bridge` alone. Dev-dependencies are ignored. Exit status 1 if a rule is broken.
- [ ] **Step 8:** Run `python3 -m unittest discover tools && python3 tools/check_deps.py`. Expected: `OK`, exit status 0.
- [ ] **Step 9:** Commit `chore: add workspace, core types and dependency rules`.

---

### Task 2: The engine and collecting changes

**Files:**
- Create: `crates/im-engine/src/{lib,changes,demo}.rs`
- Test: `crates/im-engine/tests/{changes,demo}.rs`

**Interfaces:**
- Consumes: the types of Task 1.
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

- [ ] **Step 1:** Write `tests/changes.rs` with a `Waker` that counts its calls:

```rust
#[test] fn burst_wakes_once_and_keeps_one_entry_per_object() {
    // marks Conversations(a) 10_000 times
    assert_eq!(waker.count(), 1);
    assert_eq!(set.take(), vec![Change::Conversations(a)]);
}
#[test] fn wakes_again_after_take()                      // count == 2
#[test] fn different_accounts_are_not_merged()           // take().len() == 2
#[test] fn every_command_result_is_delivered_in_order()  // 3 CommandDone, in order
#[test] fn mark_during_take_is_never_lost()              // 4 threads, each marks 1_000 different objects
```

- [ ] **Step 2:** Run `cargo test -p im-engine --test changes`. Expected: FAIL, because `ChangeSet` is missing.
- [ ] **Step 3:** Write `ChangeSet`: one `Mutex` holds the objects in the order they were added, the results of commands, and the flag `awake`. Call `wake()` after releasing the lock, and only when `awake` turns from false to true; `take()` resets the flag under the same lock.
- [ ] **Step 4:** Run again, expected PASS.
- [ ] **Step 5:** Write `tests/demo.rs`: `demo_data_is_deterministic` (two engines give the same list), `open_returns_newest_page` (50 messages, ascending times), `load_older_never_exceeds_window` (10 calls, length ≤ 200), `load_older_reaches_first_message`, `unknown_account_returns_empty`.
- [ ] **Step 6:** Write `demo.rs` and `Engine`. Data is made from its index and not kept in memory. A window beyond 200 drops the newest.
- [ ] **Step 7:** Run `cargo test -p im-engine`, expected PASS. Commit `feat(engine): coalesce changes and serve demo data`.

---

### Task 3: The bridge between Rust and C++

**Files:**
- Create: `crates/im-bridge/{Cargo.toml,src/lib.rs}`, `CMakeLists.txt`, `CMakePresets.json`, `app/core/CoreClient.{h,cpp}`
- Test: `app/tests/tst_bridge.cpp`

**Interfaces:**
- Consumes: `Engine`, `Change`, `Waker`.
- Produces, in the C++ namespace `im::ffi`: shared structs `ConversationItem`, `MessageItem`, `ChangeItem`; account ids pass as hex text. Produces for C++:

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
    void commandDone(quint64 request, int errorCode);   // 0 is success
};
```

`conversationKey` is `"d:<id>"` for one person and `"g:<id>"` for a group.

- [ ] **Step 1:** Write `tst_bridge.cpp` with Qt Test: `returnsDemoConversations` (1,000 entries), `unicodeSurvives` (`"Nguyễn Đức 👨‍👩‍👧"` and empty text), `openEmitsMessagesChanged` (`QSignalSpy` within 1 second), `signalsArriveOnGuiThread`, `panicBecomesErrorCode` (a function that only exists with the feature `test-hooks`, returns `Internal`, and the next command still works), `destroyWhileWaking` (made and destroyed 100 times while another thread marks changes).
- [ ] **Step 2:** Write the CMake part: Corrosion `v0.6.1` through `FetchContent`, `corrosion_import_crate`, `corrosion_add_cxxbridge`; presets `dev`, `release`, `asan`. Pin `cxx = "=1.0.206"`.
- [ ] **Step 3:** Run `cmake --preset dev && cmake --build --preset dev`. Expected: it does not link, because `CoreClient` is missing.
- [ ] **Step 4:** Write `im-bridge`. Every exposed function is wrapped in `std::panic::catch_unwind`; a panic becomes `ErrorCode::Internal`, and the log only gets the place. The waker on the C++ side holds a shared atomic flag "still alive", and reaches the interface's thread with `QMetaObject::invokeMethod(..., Qt::QueuedConnection)`.
- [ ] **Step 5:** Write `CoreClient`: when woken, it calls `take_changes()` once and emits signals.
- [ ] **Step 6:** Run `ctest --preset dev`, then `ctest --preset asan`. Expected: PASS, and AddressSanitizer finds nothing.
- [ ] **Step 7:** Commit `feat(bridge): expose the engine to Qt with typed values`.

---

### Task 4: The window and two virtual lists

**Files:**
- Create: `app/main.cpp`, `app/models/*`, `app/ui/*.qml`
- Test: `app/tests/tst_models.cpp`

**Interfaces:**
- Consumes: `CoreClient`.
- Produces: `ConversationModel` (roles `key, title, preview, timestamp, unread`) and `MessageModel` (roles `localId, body, senderName, timestamp, outgoing, state, kind`), both with the property `account`; `MessageModel` also has `conversationKey` and `Q_INVOKABLE void loadOlder()`. Command line option `--demo <conversations> <messages>`.

- [ ] **Step 1:** Write `tst_models.cpp`, using `QAbstractItemModelTester` for both: `movedConversationEmitsMoveNotReset`, `changedPreviewEmitsDataChangedForOneRow`, `prependOlderEmitsInsertAtStart`, `switchConversationShowsOnlyNewRows`. Each checks that `modelReset` is not emitted, except when the conversation changes.
- [ ] **Step 2:** Run, expected FAIL.
- [ ] **Step 3:** Write both models. They compare the old and the new version by key and emit insertions, removals, moves and changes of single rows.
- [ ] **Step 4:** Run again, expected PASS.
- [ ] **Step 5:** Write the QML with `qt_add_qml_module`, compiled ahead of time. `ListView` sets `reuseItems: true`; the message list uses `verticalLayoutDirection: ListView.BottomToTop`; scrolling near the beginning calls `loadOlder()`. The text box is a `TextArea`.
- [ ] **Step 6:** Run `xvfb-run semlz --demo 1000 10000 --screenshot out.png --quit-after 3000` and look at the picture. Expected: both lists, accents drawn correctly, no QML warnings.
- [ ] **Step 7:** The user opens it through WSLg and types Vietnamese with their input method. Record the result in `docs/testing/ime.md`.
- [ ] **Step 8:** Commit `feat(app): show demo conversations in virtualized lists`.

---

### Task 5: Benchmark and one command for all checks

**Files:**
- Create: `bench/measure.py`, `bench/budgets.json`, `tools/check.sh`, `tools/check_package.py`, `docs/performance/baseline.md`
- Modify: `app/main.cpp` (mode `--bench <json file>`)

**Interfaces:**
- Produces: `measure.py --binary <path> --out <json>`; the result has `private_mb_active`, `private_mb_hidden`, `startup_ms`, `switch_p95_ms`, `scroll_p95_frame_ms`, `idle_cpu_percent`.

- [ ] **Step 1:** Write `budgets.json` after section 8 of the design: `150, 60, 1000, 100, 16.7, 0.5`.
- [ ] **Step 2:** Write tests for the function `compare(result, budgets) -> list[str]`: within the budget passes, 10 % over still passes, 11 % over names the figure, a missing figure is an error.
- [ ] **Step 3:** Write `--bench`: measure the time until the first frame with the list; change the conversation 100 times; scroll through 10,000 messages and record every frame with `QQuickWindow::frameSwapped`; hide the window and destroy the QML tree; wait 10 seconds to measure the idle CPU. Memory is PSS from `/proc/self/smaps_rollup`. Do not call `malloc_trim` or anything else that forces memory to be released.
- [ ] **Step 4:** Write `check_package.py`: it fails if the package folder has files like `*WebEngine*`, `*webkit*`, `*WebView2*`. Test it with a temporary folder.
- [ ] **Step 5:** Write `tools/check.sh`: runs `cargo test --workspace`, `cargo clippy -- -D warnings`, `check_deps.py`, the Python tests and `ctest` side by side; prints the result of each and exits with something other than 0 if one failed.
- [ ] **Step 6:** Measure the `release` build three times and record the median in `baseline.md` with the computer and the way of drawing. Measure `QT_QUICK_BACKEND=software` as well.
- [ ] **Step 7:** If the empty application already exceeds a budget, stop and tell the user the figures and the cause before changing the budget.
- [ ] **Step 8:** Commit `test: add performance budgets and a single check command`.

---

### Task 6: Building on three systems

**Files:**
- Create: `.github/workflows/build.yml`

- [ ] **Step 1:** Ask the user whether they agree to a GitHub repository, its name, private or public, and tell them the account's limit of Actions minutes. If not, skip the remaining steps and write "Windows and macOS not verified" in `baseline.md`.
- [ ] **Step 2:** Write the workflow with a matrix of `ubuntu-latest`, `windows-latest` (MSVC), `macos-latest`: install Qt 6.10.2, run the tests, build `release`, collect the libraries with `windeployqt`/`macdeployqt`, run `check_package.py`, upload the packages. The benchmark only blocks on Linux.
- [ ] **Step 3:** Push and wait until all three are green. Expected: three artifacts, each ≤ 45 MB compressed; if larger, note it and report it.
- [ ] **Step 4:** The user runs the Windows package with `--demo 1000 10000` and types with UniKey or EVKey. Record it in `docs/testing/ime.md`.
- [ ] **Step 5:** Commit `ci: build and test on Linux, Windows and macOS`.

## Milestone 0 is done when

`tools/check.sh` is green, the baseline is in `baseline.md`, and three packages run (or the Windows and macOS part is clearly noted as postponed).
