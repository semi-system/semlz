# Trying milestone 2 with the real service

Use a spare account. The program `try_out` (`crates/im-engine/examples/try_out.rs`) goes through the steps of the first table by itself and only sends to one's own
notes.

| What | Result |
|---|---|
| Replying to one's own message | Passed, 2026-12-27 |
| Reacting and taking it back | Passed, 2026-12-27 |
| Recalling, deleting on our side | Passed, 2026-12-27 |
| Sending two pictures at once, fetching them again | Passed, 2026-12-27: 0.1 seconds, no cookies needed |
| Sending a file of 3 MB | Passed, 2026-12-27: 1.6 seconds, the address comes over the socket |
| Pinning, silencing, labelling, and back again | Passed, 2026-12-27: 16 to 46 ms |
| Making, listing and removing a reminder, also a weekly one | Passed, 2026-12-27 |

## With a second person

Since 2026-12-27, with `look` (`crates/im-engine/examples/look.rs`), which fetches messages into a copy of the data and only prints their kinds. Never run it on
an account that is open in Semlz: both would push each other aside.

| What | Result |
|---|---|
| Text that came while the application was closed; name, picture, unread count | Passed |
| An album of three pictures, a sticker | Passed |
| Receiving and saving files | Passed after a fix: they are at `dlfl.vn`, which had been refused |
| A voice message | Passed: right duration, decoded, and turned into text by the service |
| A reply | Passed after a fix: `globalMsgId` of the original may be 0 |
| A recalled message | Passed, its content is kept |
| Place, contact card, reminder, bank card | All received and shown. A banking application reads the VietQR code that Semlz draws |
| Group messages, the group's name, being mentioned | Passed |
| A reaction by someone else | Passed: the heart shows after about 5 seconds |
| Text, reply and a picture with words sent to someone | Passed: the phone shows all three, and the quote |
| Seeing that others have received, seen, or are typing | Passed after fixes: "received" after 0.3 to 0.7 seconds. Both sides need "seen" switched on |
| A reminder that is due | Passed: the service sends a notice, which counts as a new message |
| Opening a conversation right at the start | Passed after a fix: it had said that there were no messages |
| Recording: uploaded, sent, fetched again and heard, passed on | Passed, in one's own notes with a generated tone, 0.5 seconds after it was recorded |
| Creating and removing a label, marking as unread and back | Passed |
| Passing on a picture, a file and text; a contact card; styled text | Accepted by the service, in one's own notes; not looked at on a phone yet |
| A picture of a real screen, also with several displays and enlarged ones | |
| Others see our reactions, "seen" and typing | |
| Sending into a group: text, reply, styled text, picture, file, sticker, recording, passing on; reacting, recalling, typing, seen, silencing, pinning, marking | Passed. The official client shows the reply, the bold part, the recalled message and plays the recording |
| A file that was passed on opens in the official client | Passed |
| Mentioning someone in a group | |
| Pictures we send show as an album on the phone | |
