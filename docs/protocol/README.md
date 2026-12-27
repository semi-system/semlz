# The Zalo protocol as Semlz uses it

This is the only source for protocol values in the code. The code is written from these documents, not from the source of other
projects. When the server behaves differently, correct the document first and the code after it.

| File | Content |
|---|---|
| [envelope.md](envelope.md) | Sealing parameters, signatures, answers, error codes |
| [login.md](login.md) | Signing in with a QR code or a password, session details, list of servers |
| [realtime.md](realtime.md) | WebSocket: frames, keys, queues, heartbeat |
| [conversations.md](conversations.md) | Friends, groups, latest messages |
| [messages.md](messages.md) | Sending text, fields of incoming messages, duplicates, recalling, replying, reactions |
| [media.md](media.md) | Kinds of messages, pictures, files, stickers |
| [transfer.md](transfer.md) | Older messages, from the phone; not implemented yet |

The exact form of every request, answer and frame, with recorded samples, is in [contract](../../contract/README.md).

How sure we are is noted with every item:

- **[live]** seen working with the real server
- **[agreed]** two reference projects do the same
- **[one source]** only one project does it this way
- **[unclear]** still has to be found out with a real session

Sources: documents and code of ctdozlite (MIT/Apache-2.0) at commit `a3bb5ea`; the behaviour of zalux-r at commit `8870c22`, for
comparison only. The data in `fixtures/` is our own invention, and all user ids there are short made-up numbers.

Zalo neither publishes nor supports this protocol. It can change at any time.
