# Pictures, files and stickers

## Kinds of messages

`msgType` tells the kind. `content` is an object or JSON as text, and so is `content.params`. **[agreed]**

| `msgType` | Kind | Number in quotes |
|---|---|---|
| `webchat`, `chat.text` | text | 1 |
| `chat.photo` | picture | 32 |
| `chat.sticker` | sticker | 36 |
| `chat.doodle` | drawing by hand, treated as a picture | 37 |
| `chat.recommended` | link, contact card, or a call that is over: see below | 38 |
| `chat.link` | link | 40 |
| `chat.video.msg`, `chat.video` | video | 44 |
| `chat.voice` | voice message | 31 |
| `share.file`, `chat.file` | file | 46 |
| `chat.gif` | animated picture | 49 |
| `chat.location.new` | place | |
| `chat.ecard` | reminder or another notice | |
| `chat.webcontent`, `chat.webcontent.v2` | drawn by the service, such as a bank card | |
| the same with `action` = `zinstant.split_bill_card` | a bill that a group is asked to split | `params.pcItem.bundle_data`, a text with `{"card_info": {card_id, group_id, reason, money}}`, where `money` is what each one pays, in dong. Its page only has made-up values in these places, and paying or confirming is for the phone (seen 2026-12-29) |
| `chat.list.action` | post of a page: an array of parts with `type`, `title`, `description`, `thumb` and `href`; the head has a `type` that begins with `l.a.header` **[official client]** | |
| `chat.todo` | task: `params.content` is what to do, `action` such as `todo.create` or `todo.delete` **[official client]** | |
| `chat.vanish` | was allowed to be read once and is gone **[official client]** | |

`chat.recommended` with the action `recommened.vip` is the card of a page, and with `recommened.stickerset` a pack of stickers. **[official client]**
A newer drawing may keep `customMsg` in `zinstant_data` instead of `params`; that it does so is a guess. **[unclear]**

Other kinds are kept as they came and shown as a line that says so. The official client for
computers does not show `chat.video.live.msg` either.

### Fields in `content`

| What we need | Where from, in this order |
|---|---|
| Address | `href`, `normalUrl`, `hdUrl`, `oriUrl` |
| Preview | `thumb`, `thumbUrl` |
| Sharp version of a picture | `params.hd`, `hdUrl`. Bubbles show `href`, because `thumb` is too small |
| Words with a picture | `title`, then `description`. Skipped if they equal the file name in the address **[one source]** |
| File name | `title`; `params.fileExt` is added if the ending is missing |
| File size | `params.fileSize`, `params.totalSize` (number or text) |
| Width, height | `params.width`, `params.height` |
| Duration | `params.duration`, in ms **[live, 2026-12-27]** |
| Sound of a voice message | `params.m4a`, then `href`. AAC-LC, 16 kHz, one channel, bare (ADTS) **[live, 2026-12-27]** |

Stickers: `content` is `{"id": n, "catId": n, "type": n}`. The still picture is at
`https://zalo-api.zadn.vn/api/emoticon/sticker/webpc?eid={id}&size=130`. **[agreed]** With `sprite` instead of `sticker/webpc` all frames of a moving one come side by side, each 130×130; `duration`
in `sticker_detail` is the time of one frame in ms, 30 to 300 in what was seen. **[live, 2026-12-27]**

### Albums

Pictures that were sent together share `params.group_layout_id`, with `id_in_group` (from 0) and `total_item_in_group`. **[agreed]**

## Downloading

GET the address in the message directly, but only over HTTPS and only from trusted domains or those where the service keeps files besides
(`FILE_DOMAINS` in `im-transport/src/hosts.rs`): files from others at `dlfl.vn` **[live, 2026-12-27]**, films at `dlmd.me`. Send no cookies. This works for pictures as well as files. **[live, 2026-12-27]**

## Uploading

The service is `file`, otherwise `https://tt-files-wpa.chat.zalo.me`. **[live for one person, 2026-12-27]** Two steps.

**1. Pieces of 2 MB.** A multipart `POST` whose field `chunkContent` carries the file name; the sealed `params` are in the query, with
`type` = 2 (one person) or 11 (group).

| | One person | Group |
|---|---|---|
| Picture | `/api/message/photo_original/upload` | `/api/group/photo_original/upload` |
| File, video | `/api/message/asyncfile/upload` | `/api/group/asyncfile/upload` |

`{"totalChunk", "fileName", "clientId", "totalSize", "imei", "isE2EE": 0, "jxl": 0, "chunkId": 1…, "toid" | "grid"}`

`clientId` is the same for all pieces. The answer to the last one has `photoId, normalUrl, hdUrl, thumbUrl` (picture) or `fileId`,
`clientFileId` (file).

**2. Sending the message.**

- Picture: `…/photo_original/send` with `photoId, clientId (text), desc, width, height, rawUrl, hdUrl, thumbUrl, hdSize (text), imei,
  zsource: -1, ttl: 0, jcp: "{\"convertible\":\"jxl\"}"`; for one person also `toid, normalUrl`; for a group `grid, oriUrl`.
  With several pictures each one adds `groupLayoutId, isGroupLayout: 1, idInGroup, totalItemInGroup, extMsgProp:
  "{\"groupMediaMsg\":{\"groupLayoutId\":…}}"`, and `desc` has to be empty: the words go as a message of their own.
- File: `…/asyncfile/msg` with `fileId, checksum (MD5 in hex), checksumSha: "", extention, fileExt, totalSize, fileSize (text), fileName,
  clientId, fType: 1, fileCount: 0, fdata: "{}", fileUrl, zsource: -1, ttl: 0`, and `toid` or `grid`.

A file's `fileUrl` comes later, over the socket: `data.controls[].content` has `act_type: "file_done"`, `fileId`, and `data.url` (`data` is an
object or JSON as text). It may arrive before the answer to the upload. Wait for at most 30 seconds. **[agreed]**

## Recordings

A voice message is uploaded and then passed on like one that somebody else had made. **[live, 2026-12-27, for one person]**

1. `POST {file}/api/message/voice/upload` or `/api/group/voice/upload`, in one piece, as AAC at 16 kHz with one channel, bare (ADTS). `duration` is in seconds here.
   The answer has a `fileId`.
2. The addresses come over the socket: `act_type: "voice_aac_success"`, `fileId`, and `data` with `"5"` (AMR) and `"6"` (AAC). **[live, 2026-12-27]**
3. `POST {file}/api/message/forward` with `toId` (not `toid`), or `/api/group/forward` with `grid` and `visibility: 0`; `msgType: 3` and `msgInfo`, JSON as text:
   `{"voiceUrl", "m4aUrl", "fileSize", "duration"}`, the duration in ms.

## Passing on, and contact cards

What is at the server does not have to be uploaded again. **[live, 2026-12-27]** Pictures and files are sent as above with their addresses, where any new number serves as `photoId` or
`fileId`; a file also needs its MD5, which is in `params.checksum` of the message that brought it. Recordings, videos and contact cards go to `…/forward`: see
[the contract](../../contract/http/file/message.forward.json).

## Stickers

The service is `sticker`, otherwise `https://tt-sticker-wpa.chat.zalo.me`. Every request is a GET. **[live, 2026-12-27]**

| Address `/api/message/sticker/…` | Body | Result |
|---|---|---|
| `category/list/v2` | empty text | `dataUrl`: the address of a JSON file, maybe compressed with gzip, that lists all packs: `id, name, iconUrl, totalImage` |
| `personalized/list` | empty text | `sticker_cates`: the packs of the account, numbers or `{cate_id}` |
| `category/sticker_detail` | `{"cid": "<id>"}` | an array of `id, cateId, type, stickerWebpUrl, stickerUrl` |
| `search` | `{"keyword", "imei"}` | an array of `cate_id, sticker_id, type` |

Sending: `POST {chat}/api/message/sticker` or `{group}/api/group/sticker` with `stickerId, cateId, type, clientId, imei, ttl: 0, zsource: -1`, and
`toid` or `grid`. Without a `type`, use 7. **[agreed]**

## Calls in a conversation

`chat.recommended` with the action `recommened.misscall`, or `recommened.calltime`, `recommened.calling` and `recommened.receivecall` for one that took place. `params` is
`{isCaller, calltype, duration, reason}`: `isCaller` says whether it was us (without it, only `calling` was), `calltype` 1 is video, `duration` is in seconds. **[one source]**

| `reason` of a missed one | |
|---|---|
| 0 | not told |
| 1 | the other side was in a call |
| 2 | it rang, and nobody answered |
| 3 | declined |
| 4, 5 | the caller gave up, after or before it rang |
