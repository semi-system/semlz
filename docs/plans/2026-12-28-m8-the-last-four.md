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

Done in Semlz. On 2026-12-28 the service took all of it, 78 messages of the test account, without an error. The phone offers
it at once, in a message of the service, with its size, its time and `Semlz` as the device. It is kept for three days. Still open: what the phone shows after restoring it.

## 3. End-to-end encrypted conversations

Everything between two people is done, and works between two accounts of Semlz with a stand-in for the service. **Nothing of it has been tried on the real service**, so it
is only offered when `encryption=true` stands under `[choices]` in `interface.ini`.

- The protocol is Signal's, in version 3, with other names for the purposes of its keys: `ZaloText`, `ZaloRatchet` and `ZaloMessageKeys`. `im_crypto::signal` is written
  from its description. It has talked with the library of the official client in both directions, 1200 messages in 40 talks.
- A sealed text is one byte for its kind (1 usual, from phones 2, 3 the first of a session) and the bytes of Signal, in base64.
- Commands of the socket: 540 gives the service our keys, 541 asks for those of a person, 542 gives more one-time keys, 543 begins a session, 544 answers it, 545 says that
  we are done with an event. Events come as `eesession`.
- `POST /api/e2ee/pc/message/sms` of the service `chat_e2e` has `listParams`, one text for each device of the other person and for our own others.
- Our identity key is made by chance and kept with everything else of the account.
- Whatever cannot be sealed is not sent at all in such a conversation.

- A picture or a file is sealed with AES-256-GCM before it is uploaded, under a number instead of its name. The key, the nonce of 12 bytes and the 16 bytes that prove it stand
  in base64 behind the address as `e2esession`; in the message only that part is sealed again. Films of the official client have `version=2`: AES-256-CTR, where every 4096
  bytes begin anew with the same counter and what does not fill a block at the end is left as it is.
- What is sealed of each kind stands in `im_chat::encrypted`, and what is sent in `contract/http/chat_e2e`.
- If a device could not open a message, the sender sends it again with the same `cliMsgId` and another `msgId`. It takes the place of the first (`chat.e2ee.replace` is only a
  name inside of the official client).
- **Groups are left out:** the official client for computers 26.12.20 has encryption of groups switched off for good and refuses it, so nobody could read what we send there. The answer to signing in agrees: `features.e2ee`
  has `enable`, but nothing that switches groups on, and every group has `e2ee` 0 (2026-12-27).

- A recording goes out as AAC and stays that, because the service cannot make another form of what it cannot hear. The official client has an address for sealed recordings among its
  uploads, but only ever passes them on, so whether a phone plays ours is open.
- A contact card names the person by the id that means the same for everyone, which `/api/gid/decrypt` turns into the usual one when somebody opens it.

Still missing: trying it with two test accounts and a phone; asking for a message again that we could not open, and
sending one again that they could not; switching it off; what a device does after it was set up again. **Care:** once a computer has keys at the service, others seal for it as well.

## 4. Calls in groups

- `/api/voicecall/group/…`: `requestcall {groupId, callId, typeRequest, data, partners}`, `request {calleeId, callId, callType, data, session, partners, groupId}`, `adduser`,
  `ringring`, `answer`, `cancel` and `endcall {calleeId, callId, callType, hostCall, data, partners}`, `join {userId, callId, hostCall, status, srcJoinCall, audiostate,
  videostate, data}`, `ping` and `broadcast {callId, hostCall, userId, callstate, audiostate, videostate, params}`, `state`, `notify`, `finish`, `sharescreen`.
- The program that makes the calls says in its own messages that groups have calls through a server that passes on what each one sends (`SFU`, with several sizes of a
  picture), beside an older way with one mixed voice (`MCU`). Packets then carry an extension of the service's own, and the room is told over the relay who is there.
- The service decides who may do it: `enable_group_call_for_user`, `enable_group_call_entry_for_group` and `group_call_max_users` in the answer to signing in.

Beginning one, taking part with sound and pictures, and asking further people in is written, see "In a group" in [calls.md](../protocol/calls.md), and only there with `groupCalls=true` under `[choices]` in `interface.ini`.

Still missing: a real call with at least three accounts, of which one is Semlz, to compare what arrives with what was read, begun by an account that the service lets do it.

## Tried, and left out

- Tasks (`/api/board/personal/…`, on the service `boards`): every question of the test account was refused with -69 on 2026-12-28, also those that the official
  client asks by itself. Not every account seems to have them.
