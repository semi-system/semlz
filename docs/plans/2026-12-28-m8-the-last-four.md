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

Commands of the socket, all with `reqId`: 631 opens a session, 630 announces the file, 632 asks what is there, 633 tells the phone to restore, 634 asks for limits.

1. 631 answers with `bkid` and `server_nonce` (base64). Both are good for about half an hour.
2. The file is a row of blocks: four bytes with the length, the lowest first, then the block. A block is a `SyncChunk` in protobuf, packed with zstd and then sealed
   with ChaCha20-Poly1305: 12 bytes chosen at random, what is sealed, 16 bytes that prove it. `zproto_backup_encryption_v1` goes along as associated data.
3. The key is HKDF with SHA-256, where the two secrets are constants of the official client:
   `HMAC(HMAC(HMAC(internal secret, client salt), server nonce ‖ client secret), "zproto_backup_key_server_base_v1" ‖ 01)`. The salt is 32 bytes that we choose.
   **Checked** against the module of the official client in both directions, with made-up data.
4. 630 takes `pc_device_name`, `min_msg_ts` (0), `size`, `original_size` (before packing), `msg_count`, `thread_count`, `crypto_version` (1), `db_format_version` (1),
   `checksum` (SHA-256 of the file in hexadecimal), `bkid` and `client_salt` (base64).
5. `POST /api/backuppc2mb/upload` takes pieces of 3 MiB as a form: `param` is the usual sealed JSON with `bkid` and `batch_data`, itself a JSON text with `last`,
   `chunk_id` from 1, `total_chunk` and `size` of the whole file; `file_data` is the piece.
6. 633 tells the phone, where the person agrees.

People and groups are named by their global ids, not by those that belong to a computer. Conversations without one are left out.

Done in Semlz, against a stand-in for the service and the phone. Still open: whether a real phone takes a file of ours, which needs the test account on a phone.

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
