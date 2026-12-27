# Semlz: design of a Zalo client for several platforms

- Date: 2026-12-26
- State: approved 2026-12-26
- Name of the application: Semlz (chosen by the user). It is only declared in `branding.cmake`; the modules have the neutral prefix `im-`, so that another name needs no
  changes in the code.

## 1. Purpose

A Zalo client for Windows, Linux and macOS, written from scratch: light, fast, clearly divided into modules, with every language where it is strong.

### Decided by the user

- New code that only follows the logic of ctdozlite and zalux-r.
- Core in Rust, interface in C++/Qt 6 (option C).
- Every function is a module of its own.
- Sessions have to allow several accounts to be signed in at the same time later on.
- Builds run in WSL.
- Licence Apache-2.0. Every change on GitHub goes through a pull request.
- Smoothness comes first: drawn by the GPU, following the refresh rate of the display in use by default; the settings offer other rates.
- FFmpeg decodes video and sound on all three systems (a reduced LGPL build, linked dynamically); the installed application stays below 100 MB. FFmpeg is there for everything
  for now. Later, parts may move to separate libraries with easier licences, so only `im-codec` knows about it (2026-12-27).
- Signing in with a QR code, or a phone number and password, chosen on the left. The password is never saved.
- The main view has a rail, the list of conversations, the chat and a column with details, as in the mock-ups approved on 2026-12-26. A button that does not work yet is not
  shown.
- Recalled messages can be seen again (decided later, replacing 12.3). They show as recalled, and a click reveals the content, if it had reached this computer before.
- Room for more privacy options over time, such as hiding "seen" one way (while still seeing it of others) and hiding or showing recalled messages. Therefore telling others is
  always separate from what is shown here, and all choices are in one place (`Preferences`). Asked for on 2026-12-27.
- Lazy loading wherever possible, and skeletons while data is on its way.
- Everything in the repository is in English. The interface is translated: texts are keys in the code, with one file for each language (2026-12-27).
- A place message shows its address only. A map in it may come later as a choice that is off by default, because the map service would learn the coordinates (2026-12-27).

Everything else in this document is the designer's proposal. What is most worth a second look is in section 12.

### Goals

1. Replace Zalo PC for everyday messaging.
2. Stay within the performance budget of section 8, measured by memory that is really allocated.
3. The core runs and is tested without an interface.
4. A second account needs no change in any functional module.

### Not intended

- Mass messaging, automatic friend requests, collecting group members, farming accounts.
- Mini apps, wallet, timeline, paid zCloud.
- A mobile version.

### It has failed if

- the package contains an embedded browser (Qt WebEngine, WebView);
- memory only looks low because the system was forced to push it out;
- data of one account reaches another;
- the interface has to be changed to test the protocol.

## 2. Constraints

- **Zalo's terms:** clause 4.7 forbids signing in with third-party software that was not approved. Accounts may be restricted, so use a spare one for development.
- **Licences of the references:** ctdozlite is MIT/Apache-2.0, zalux-r is GPL-3.0. See section 9 for how we work.
- **Qt:** only modules under the LGPL-3.0, linked dynamically.
- **An unpublished protocol:** Zalo can change it at any time, so it has to be replaceable without touching the interface.
- **End-to-end encryption:** both references send messages with `isE2EE = 0`. The first version only recognizes encrypted conversations and says that they are not supported.
- **Development machine:** WSL Ubuntu 26.04, 16 threads.
- **macOS** cannot be built from WSL.

## 3. Options considered

| Option | For | Against |
|---|---|---|
| A. All in Rust, interface with GPUI | One build system | GPUI is young, needs a GPU, and many components would have to be made |
| B. All in C++, Qt 6 | A mature interface | Memory safety is up to us when reading data from the network |
| **C. Core in Rust, interface in C++/Qt 6 (chosen)** | A safe core, a mature interface | Two build systems and a layer between them |

C was chosen because untrusted data is read in Rust, while Qt takes care of drawing text, input methods and long lists.

## 4. Architecture

```text
┌──────────────── Interface: C++20 + QML ────────────────┐
│ login │ chat │ contacts │ settings │ call │ platform    │
└───────────────▲───────────────────────┬────────────────┘
          typed snapshots           typed commands
┌───────────────┴──── im-bridge ────────▼────────────────┐
│ im-engine: accounts, coordination, collecting changes   │
├────────────────────────────────────────────────────────┤
│ im-auth │ im-chat │ im-contacts │ im-sync │ im-media │ im-call │
├────────────────────────────────────────────────────────┤
│ im-transport │ im-store │ im-codec                      │
├────────────────────────────────────────────────────────┤
│ im-crypto │ im-model                                    │
└────────────────────────────────────────────────────────┘
```

### Rust modules

| Module | Task | Must not |
|---|---|---|
| `im-model` | Data types, ids, error codes | do input or output |
| `im-crypto` | AES-CBC/GCM, signatures, sealing parameters, cryptography of syncing | do input or output, keep session state |
| `im-transport` | HTTP, proxies, WebSocket frames, reconnecting | understand messages |
| `im-store` | Encrypted SQLite, schema upgrades, search | use the network |
| `im-codec` | Sound and video through FFmpeg, microphone, loudspeaker, camera | know about Zalo |
| `im-auth` | Signing in with QR code or password, device identity, keeping and restoring sessions | keep global variables |
| `im-chat` | Conversations, messages, reactions, seen, queues | draw anything |
| `im-contacts` | Friends, groups, names, how conversations are arranged | |
| `im-sync` | Syncing history from the phone | |
| `im-media` | Uploads and downloads, disk cache, decoding pictures | |
| `im-call` | Signalling, relays, RTP/SRTP, jitter buffer | |
| `im-engine` | Life of the accounts, connecting the modules | hold protocol logic |
| `im-bridge` | Converting types between Rust and C++ | hold any logic of its own |

### Rules for dependencies

1. A module only depends on lower layers.
2. Modules of the functional layer do not call each other. `im-engine` connects them.
3. No Rust module below `im-bridge` knows about Qt.
4. CI reads `cargo metadata` and fails if one of these is broken.

### On the C++ side

- `app/`: start, life of the window.
- `models/`: `QAbstractListModel` for conversations and messages.
- `ui/`: the screens in QML, compiled ahead of time.
- `platform/`: tray, notifications, starting with the system.

## 5. Sessions and several accounts

The central unit is `AccountSession`. Every signed-in account has exactly one, and no state of the account lives outside of it.

```text
Engine
 ├─ shared: tokio runtime, decoding threads, TLS connections, limit of the memory cache
 └─ accounts: AccountId → AccountSession
      ├─ AccountSession A  (foreground)
      └─ AccountSession B  (background)

AccountSession
 ├─ identity      device id, time of the first start, session profile
 ├─ credentials   session key and cookies, wiped from memory at the end
 ├─ endpoints     the servers that Zalo has named
 ├─ store         a database file of its own, with its own key
 ├─ realtime      a WebSocket of its own
 ├─ services      chat, contacts, sync, media, call
 └─ cancel        one signal that stops every task below
```

### Rules

1. **No global variables for account data.** zalux-r keeps its cookies and core in `static` variables and cannot run two side by side. CI refuses mutable `static` state in the
   functional modules.
2. **Every command and event carries an `AccountId`.** The interface never sends a command "for the current account".
3. **The session puts the cookies into each request itself.** The shared HTTP client has no cookie store.
4. **The device identity is made once per account** and stays the same over restarts.
5. **Ending a session ends all of it:** signal `cancel`, wait for the tasks, close the database, wipe the keys. Late results are dropped, because the session that owned them is
   gone.

### Life of a session

```text
Empty → WaitingForScan → WaitingForConfirmation → Connecting → Online ⇄ Offline
                                                     │            │
                                                     └─ Expired ◄─┘  (keeps the history, invites to scan again)
```

- `LoginAttempt` is separate from `AccountSession`. A session is only made or opened once the account's id is known, so adding account B does not affect account A.
- Signing in again to a known account uses its old data.
- Expired is not offline: only the server's codes for a refused session lead to `Expired`.
- Signing out keeps the history on this computer. Deleting data is a command of its own that asks first.

### In the background

An account that is not on screen keeps its WebSocket and writes new messages to its database, but holds no rows or pictures in memory. Its calls still ring. There is only one
call at a time in the whole application.

### On disk

```text
<data folder>/
  accounts.json                the accounts, without secrets
  accounts/<AccountId>/
    store.db                   encrypted SQLite
    session.bin                the encrypted session
    media/                     cache of pictures and files
```

- `AccountId` is random and local. It is not the Zalo id, so that paths do not give anybody away.
- The keys of `store.db` and `session.bin` are in the system's key store, one entry per account: Credential Manager, Keychain or Secret Service.
- On Linux without Secret Service the key is in a file with mode `0600`, and the user is told that this protects less.

### Session profile

`SessionProfile` holds the client type, the protocol version and the user agent in one place. The default is the desktop profile (type 23), like zalux-r, because it supports
group calls. ctdozlite uses the web profile (type 30) and has to upgrade its session for them. The consequence, according to other projects: Zalo allows one desktop session per
account, so Zalo PC is signed out.

### The test that must exist

Two fake accounts run at the same time against a fake server, sending and receiving in turn, and one session is ended in the middle. No request carries the wrong cookie, no row
is in the wrong database, and the other session is not interrupted.

## 6. The bridge and how data flows

`cxx` checks the types of both sides at compile time, and Corrosion lets CMake call Cargo. `cxx-qt` is not used, so that the core stays free of Qt.

- **Commands** (C++ → Rust): typed functions that return a request number at once and never wait for the network.
- **Changes** (Rust → C++): the core marks what has changed and wakes the interface once. The interface fetches the latest version of what it shows. A burst of messages causes
  one update per frame, and no queue grows without limit as the event channel of zalux-r does.
- **No JSON across the bridge.** Zalo's JSON becomes typed data as soon as it arrives.
- **Errors:** typed codes that the interface puts into words. Panics in Rust are stopped at the bridge and logged.

Sending a message:

1. The interface calls `send_text(account, conversation, text)`.
2. The core writes the message as "sending" to the database; the interface shows it at once.
3. The core sends it over HTTP. On success it gets the server's id; on failure it turns to "failed, click to send again".
4. The copy that comes back over the WebSocket is merged by the client's id and makes no second row.
5. If time runs out without a clear result it is not sent again automatically, to avoid doubles.

When reconnecting: wait longer each time with some randomness, go on with the queues from the last saved id, then fill gaps in the group history.

## 7. Storage

- SQLite encrypted with SQLCipher, in WAL mode. One writing thread, two reading connections for each open account, one for those in the background.
- Main tables: `conversations`, `messages`, `reactions`, `attachments`, `contacts`, `groups`, `group_members`, `cursors`, `drafts`, `deleted`.
- Typed columns for everything that is shown. Messages of unknown kinds keep their original in a column, so that a later version can read them.
- Messages are ordered by `(time, id)`. Each is unique by the server's or the client's id within a conversation.
- Search with FTS5, without Vietnamese accents, including "đ" as "d".
- Every upgrade of the schema runs in one transaction and has a test from the version before.

## 8. Performance

### Budget

These are proposed goals, not measurements. Milestone 0 measures the empty application and corrects them if needed.

| Figure | Goal |
|---|---|
| Private memory in use, 1,000 conversations | ≤ 150 MB |
| Private memory in the tray | ≤ 60 MB |
| Each further account in the background | ≤ 10 MB |
| Start until the conversations are seen | ≤ 1 second |
| Changing the conversation, p95 | ≤ 100 ms |
| Scrolling through 10,000 messages | The display's refresh rate; work per frame p95 ≤ 4 ms, enough for 240 Hz |
| CPU when idle | < 0.5 % of a core |
| Installed size | ≤ 100 MB |

Measured as Private Bytes (Windows), PSS (Linux) and physical footprint (macOS).

### How

- The interface holds at most 200 messages around what is seen; the rest is in SQLite.
- Lists only create the rows that are visible, and reuse them.
- Lazy loading: messages in pages of 50; pictures, stickers and files only when scrolled near; screens, dialogs and menus only when opened.
- Skeletons only show after waiting for more than 150 ms, so that quick actions do not flicker.
- Pictures are decoded at the size they are shown, outside the interface's thread. At most 48 MB for the whole application, 8 MB when hidden.
- In the tray the interface is destroyed; the core goes on.
- The display sets the pace of drawing (vertical sync), also after moving to another display.
- Nothing is redrawn by a clock. Animations stop when out of sight.
- QML is compiled ahead of time; logic is in C++ and Rust.

CI runs the benchmark with sample data and fails if a budget is exceeded by more than 10 %.

## 9. Following the logic only

1. Read the references and write the behaviour down in `docs/protocol/`: addresses, fields, order, errors. Copy no code.
2. Prefer the documents and code of ctdozlite. Use zalux-r only to compare behaviour.
3. Write the code from `docs/protocol/`, with this project's own structure and names.
4. Verify with test vectors and real sessions of the user.

This lowers the legal risk but is no true clean room, because the same person reads the source and writes the code. Ask a lawyer before any commercial release.

## 10. Tests and builds

- **Automatic:** crypto vectors, WebSocket frames, a fake Zalo server, database upgrades, two accounts side by side, the C++ list models. CI never calls the real servers.
- **By hand, with the user:** scanning the code with a spare account; typing Vietnamese with UniKey, EVKey, Fcitx5, IBus and the input method of macOS.
- **The log** holds no message contents, cookies, keys or phone numbers; there is a test for that.
- **Linux:** built and run in WSL.
- **Windows and macOS:** GitHub Actions.
- CI scans the package and fails if it finds Qt WebEngine or a webview library.

## 11. Order of work

The project has many independent parts. Each milestone has its own plan and ends with something that runs.

| Milestone | Content | Done when |
|---|---|---|
| 0. Foundation | Structure, bridge, CI, benchmark, an empty window | Commands go through the bridge and back; there is a baseline; it builds on three systems |
| 1. Basic messaging | QR sign-in, `AccountSession`, realtime, conversations, sending and receiving text, encrypted storage | Real messages can be exchanged; no new scan after a restart; the two-account test passes |
| 2. Everyday use | Pictures, files, stickers, replies, reactions, recalling, mentions, search, notifications, tray, settings (with a frame limit). Then, as far as the server allows: voice messages, labels, pins, reminders, contact cards, screenshots, rich text, application lock | It replaces Zalo PC for messaging |
| 3. Several accounts and contacts | Adding and changing accounts, friends, groups and their permissions, syncing from the phone | Two accounts receive messages at the same time |
| 4. Calls | Voice with one person, video with one person, then groups | Calls with phones that use the official Zalo |
| 5. Release | Installers, signing, updates | It can be installed and updated on three systems |

What comes after all of these is in [later.md](../plans/later.md), such as marking text inside pictures.

The core supports several accounts from milestone 1; milestone 3 only adds the interface.

## 12. Decisions worth a second look by the user

1. The desktop profile is the default, so Zalo PC is signed out.
2. Calls come last among the functions.
3. ~~Recalled messages cannot be seen.~~ The user wants them to be.
4. The interface for several accounts is in milestone 3.
5. Windows and macOS are built on GitHub Actions.

## 13. Left to whoever writes the code

Names of functions and files, details of the schema, helper libraries, the exact layout of each screen (with mock-ups to approve at the start of milestone 1), and how the tests
are divided.
