# Messages from the phone

The server keeps no history for desktop clients. The official one asks the phone, which encrypts what it has, uploads it in batches, and tells their addresses. Put
together from two other clients, and seen working with a real phone on 2026-12-27.

## Asking

All over the socket. `syncId` is 32 random letters and digits and names one request; answers are controls (`601`) with `act_type: "transfer_sync2"` whose `data.syncId` is the same.

Each body is wrapped once more: `{data: …, reqId: "req_…"}` with a name of our choice. Without it the server says nothing at all.

| Frame | `data` |
|---|---|
| `590-0` asks | `{syncId, syncType: 0, ek, ik, toDevice: 0, tempKey: "", deviceName, req: {type, priority, queries: [{partition, from, to, limit}], batchSize: 2000}, ver: 1, ussidx}` |
| `591-0` ends it, always | `{syncId, toDevice: 0, reason}`: 0 given up, 1 done, 2 failed |
| `592-0` wakes the phone, once, when it says it is idle | `{syncId, toDevice: 0}` |

- `type` is `conversation` first, with one query for the empty partition, priority 0; then `message`, priority 2, with up to 30 queries per request. A partition is `oneone/<id>` or
  `group/<id>`, with the ids that came with the conversations.
- `ussidx` counts the requests of one transfer from 0. `ik` stays the same for all of them, `ek` is new for each. Both are public keys in base64: a byte `05` and 32 bytes of Curve25519.
- `from` and `to` are in ms, `limit` 2147483647 is none.

Controls:

- `act: "transfer_status"`, `status`: 1 active, 2 idle, **3 waits for a yes on the phone**, 4 and 5 agreed, 6 declined, 7 cancelled, 8 busy, 9 not enough room, 10 signed out.
- `act: "upload_batch"`: `{idx, isLast, err, msgUrl, batchType, scopes: [{partition, from, to}]}`; `batchType` 2 carries the keys, 1 only messages. `act: "transfer_error"` is a batch with
  `errorCode`. All batches are there when as many have come as the last one says.

## What is at the addresses

A file is a list of pieces: four bytes of length, little endian, then the piece. A piece of a batch with keys is protobuf:

| Field | |
|---|---|
| 1 `session_id` | SHA-256 of the phone's `ik`, ours, and our `ek`, 32 bytes each |
| 2 `ssk` | 125 bytes: salt 32, version `01`, one-time public key 32, nonce 12, 48 encrypted |
| 3 `signature` | XEdDSA by the phone's `ik` over `06 03`, `session_aad` as eight bytes little endian, and `ssk` |
| 4 `identity_key` | the phone's `ik` |
| 5 `encrypted_data` | nonce 12, then the data |
| 6 `version` | 1 |
| 7 `session_aad` | a number |

1. Check the session id and the signature. Refuse keys of small order and shared secrets of zeros.
2. `session_aad` seeds PCG32 (multiplier 6364136223846793005, increment 11634580027462260723); eight outputs, little endian, are the key of ChaCha20 with a nonce of zeros, whose first 16
   bytes are `a1` and `a2`, eight each.
3. The secret is SHA-256 over three agreements: the phone's `ik` with our `ek`, the phone's `ik` with our `ik`, the one-time key with our `ek`.
4. HKDF-SHA256 with a salt of 32 zeros and the info `01`, the phone's `ik`, our `ik`, our `ek`, the one-time key, `a1` gives a key; ChaCha20-Poly1305 with it and the additional data `01` +
   `ZaloTrustedSync` opens the 48 bytes to a seed of 32.
5. HKDF-SHA256 of the seed with the salt from `ssk` and the info `ZaloSyncKey` is the session key. It opens `encrypted_data`, with the session id, `a2` and `01` as additional data.

A piece of the other batches is a salt of 32 bytes, a nonce of 12, and the data. Its key is HKDF-SHA256 of the session key with that salt and the info `ZaloSyncMsgSecure`; the additional data
is the session id, `session_aad` little endian, `01`, and the salt.

What comes out is compressed with zstd, and then protobuf again:

- Conversations: `{1 platform, 2 [{1 id, 2 kind (1 person, 2 group), 3 answered by us, 4 last time, 5 last server id, 6 last client id}]}`
- Messages: `{1 platform, 2 [{1 partition, 2 [message]}]}`, a message being `{1 sender, 2 client id, 3 status, 4 type, 5 time, 6 server id, 7 content, 8 meta}`, where `type` is a number of the
  phone's own, see below, and `meta` `{1 [attachment], 2 [mention], 3 reference, 4 quote, 5 properties, 6 ttl}`. An attachment has the fields of `content` in messages: `{1 type, 3 action,
  4 params, 5 title, 6 href, 7 thumb, 8 description, 9 catId, 10 id, 11 childnumber}`; a mention `{1 uid, 2 pos, 3 len, 4 type}`; a quote `{1 attach, 2 owner, 3 time, 4 name, 5 client id,
  6 server id, 7 text, 8 type}`.

The kinds, which are not the numbers of the server; a kind of 0 is left out of the record like every 0:

| | | | | | |
|---|---|---|---|---|---|
| 0 text | 2 drawing | 3, 4, 31 picture | 6 recording | 10 sticker | 12 link or contact card |
| 15 cards of a company, several attachments | 18 place, with `lat` and `lo` | 19 video | 20 something that happened | 21 reminder or notice | 22 file |
| 23 GIF | 24, 53 drawn by the service | 26 poll | 33 deleted | 36 recalled, in its own place | |

A third of the messages of one phone had no server id (**[live]**, 2026-12-27). They are kept under the client id, and left out if a message with the same one is there already.

People and groups have other ids in here. `GET /api/gid/decrypt` of the service `profile` turns up to 50 at a time back: `{globalUids: "[…]"}`, JSON as text; the answer has another `data` inside. The id −1 in mentions is everyone.
