# WebSocket

## Connecting

`{zpw_ws[i]}/?zpw_ver=690&zpw_type=23&t={now in ms}`, with `Origin`, `Referer`, `User-Agent` and the session cookies. The `/` before the `?` is
needed, otherwise the server answers 501. **[live]** When reconnecting, go on to the next address of the list; the close code 3002 means that this
server does not have the session. **[one source]**

## Frames

```text
byte 0      version, always 1
byte 1–2    cmd, u16 little-endian
byte 3      subCmd
byte 4…     JSON in UTF-8, may be empty
```

For example, `cmd 510, sub 1` starts with `01 fe 01 01`. **[live]**

The JSON we get is `{"key": ..., "encrypt": n, "data": "..."}`. `key` (base64, 16 or 32 bytes) is only in the first frame, `cmd 1`, and serves the
whole connection. A new connection has a new key.

| `encrypt` | `data` |
|---|---|
| 0 | Plain JSON, or JSON as text |
| 1 | base64 → decompress |
| 2 | base64 (maybe percent-encoded) → AES-GCM → decompress |
| 3 | base64 (maybe percent-encoded) → AES-GCM |

AES-GCM: `iv (16 bytes) | additional data (16 bytes) | ciphertext and tag`. The IV is 16 bytes long, not 12. Compression is gzip, zlib or bare
deflate; the first bytes tell which. **[live]** At most 16 MB after decompression.

## After connecting

1. The server sends `cmd 1` first. `error_code` 600 here or in any other frame means that the session has ended. **[agreed]**
2. It lists the queues in `data.qCmds` and `data.ctrl_qCmds`: `[{"cmd": 510, "subCmd": 1}]`.
3. Pull every listed queue with that same `cmd, subCmd`. Pulling one that is not listed closes the connection with code 3002.

```json
{"first": true, "reqId": "req_0", "lastId": 1, "preIds": []}
```

4. If the answer has a `data.more` other than 0 and a `data.lastActionId`, go on with `first: false, lastId: <lastActionId>`. Stop when `more` is 0
   or `lastActionId` stays the same. **[agreed]**
5. After reconnecting, start from the saved `lastActionId` with `first: false`.

`more` may be a number, text or a boolean; `lastActionId` a number or text. Save it as text.

## Commands

| cmd | Meaning |
|---|---|
| 1 | The key and the list of queues |
| 2 / sub 1 | Heartbeat, body `{"eventId": <ms>}` |
| 501, 521 | New messages: one person, groups |
| 510, 511 | Answers to pulling messages: one person, groups |
| 502, 522 | Received and seen |
| 601, 603 | Something was done: an upload is ready, pinned conversations, silence, labels or marks changed, reminders, notes and pinned messages, words of a voice message |
| 602 | Someone is typing |
| 610, 611, 612 | Reactions |
| 3000 | The same session was opened somewhere else |

The queues listed for profile 23 on 2026-12-26: 510/1, 511/1, 513/0, 516/0, 518/0, 603/1, 610/1, 611/1. Every page has `msgs`, `groupMsgs`,
`delivereds`, `seens`, `clearUnreads`, `lastActionId`, `more`; 603, 610 and 611 have `reacts` and `reactGroups`. **[live]**

Messages are in `data.msgs` (one person) and `data.groupMsgs` (groups). Unknown commands are ignored without closing the connection.

## Heartbeat and noticing a lost connection

- Send `cmd 2` every 90 seconds; the server may ask for something else with `pingInterval` (ms), which we keep between 30 and 150 seconds.
  **[one source]**
- After 30 silent seconds, send a WebSocket ping; after 75 the connection counts as lost.
- If the wall clock is ahead of the monotonic one by more than 15 seconds, the computer has just woken up: reconnect at once.
- Reconnect after 1, 2, 4… at most 30 seconds, with some randomness; back to 1 second once it was online for 10 seconds.
- After cmd 3000, wait 60 seconds: coming back at once would only push the other one aside, and so on for ever.
