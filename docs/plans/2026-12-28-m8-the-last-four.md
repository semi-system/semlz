# Milestone 8: screens in calls, backups for the phone, encrypted conversations, calls in groups

Wanted by the user on 2026-12-28. What follows was read in the scripts of the official client for computers (26.12.20) and is in our own words; nothing of
its code is taken over. **Nothing here has been tried yet** unless it says so.

Each part is a branch and a pull request of its own, in this order: from what is surest to what is least known.

## 1. Showing the screen in a call with one person

- Done in Semlz, tried with a stand-in for the service only.
- `GET /api/voicecall/requestsharescreen` with `uidTo`, `callId` and `status` tells the other side that it begins or ends.
- The pictures themselves are made by a program of its own, so whether they go the same way as those of a camera is open. Our first try sends them that way.
- Where the pictures come from: FFmpeg, on a thread of its own (GDI on Windows, XCB on X11, AVFoundation on macOS). On Wayland the portal gives a stream through PipeWire, which would be
  another library; there, the button says that it is not possible yet.

## 2. A backup that the phone restores

Over the socket, then over HTTP, as the official client does it:

1. Command 631 opens a session: `bkid` and `server_nonce`. It is good for about half an hour.
2. The messages are written in blocks: protobuf (`SyncChunk` with conversations, or with partitions of messages), then zstd, then encrypted. The key comes from
   `server_nonce`, a salt that we choose, and a constant that is part of the program.
3. Command 630 announces the file: `pc_device_name`, `min_msg_ts`, `size`, `original_size`, `msg_count`, `thread_count`, `crypto_version`, `db_format_version` and
   `checksum` (SHA-256), with the salt.
4. `POST /api/backuppc2mb/upload` takes it in pieces: `param` is the usual sealed JSON with `bkid` and `batch_data` (`last`, `chunk_id` from 1, `total_chunk`,
   `size`), and `file_data` the piece.
5. The phone is told to restore it, and asks the person.

The module that encrypts is WebAssembly. It can be run beside ours, with made-up data, to see that both make the same.

## 3. End-to-end encrypted conversations

- The protocol is that of Signal: identity, signed and one-time keys, sessions between devices, and sender keys in groups. It is published, so it can be written
  from its description. The libraries that exist are under the AGPL and cannot be used here.
- Messages go to `/api/e2ee/pc/message/…` and `/api/e2ee/pc/group/…`; `/api/group/getlg/e2ee` lists the groups that have it.
- Still to be read: how keys are registered and asked for, the form of a sealed message, and what happens to one that cannot be opened.
- **Care:** keys belong to a device, and a mistake could make messages unreadable elsewhere. Only between accounts made for testing, and only when the user says so.

## 4. Calls in groups

- `/api/voicecall/group/…`: `requestcall`, `request`, `adduser`, `ringring`, `answer`, `cancel`, `join`, `ping`, `state`, `broadcast`, `notify`, `endcall`, `finish`,
  `sharescreen`. Most take `callId`, `callType`, `hostCall`, `partners` and `data`.
- Sound and pictures are the business of a program of its own, which is not written in a script. Whether everybody's voice comes by itself or already mixed has to be seen
  in a real call. It needs at least three accounts.
