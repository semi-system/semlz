# Messages

## Sending text

| | One person | Group |
|---|---|---|
| Address | `POST {chat}/api/message/sms` | `POST {group}/api/group/sendmsg` |
| Body | `toid, message, clientId, imei, ttl: 0` | `grid, message, clientId, imei, visibility: 0` |

**[live for one person, 2026-12-26]** `clientId` is a number, the current time in ms, and must always grow within an account. The answer has
`msgId`, as text or a number. The greatest length of a message: **[unclear]**, several sources say about 2,000 characters; if the
server refuses, we report it and do not cut the text.

## Incoming messages

| Field | Meaning |
|---|---|
| `msgId` | The server's id |
| `cliMsgId` | The sender's id; for messages of ours it is our `clientId` |
| `uidFrom` | The sender. `"0"` or our own id for outgoing ones |
| `idTo` | Outgoing to one person: the receiver. In a group: the group's id |
| `dName` | The sender's name |
| `ts` | Time in ms, text or number |
| `msgType` | `webchat` is ordinary text |
| `content` | Text for `webchat`; an object for other kinds |

Which conversation it belongs to: group → `idTo`; outgoing to one person → `idTo`; incoming from one person → `uidFrom`. Every id may be
a number or text. **[agreed]**

A `webchat` whose `content` is an object (with a quote or a mention) has its text in `content.title`. **[one source]**

Kinds other than `webchat` that we do not know are kept as they came and shown as a line that says so. The same goes for messages whose
`isE2EE` is not 0, with a line of their own for end-to-end encryption. Messages that come with the commands 535, 551 and 552, or from the queues 513, 514, 515, 713 and 715, are sealed without saying so
themselves. **[official client]** A text that has got here in another way is known by its first bytes, see "Encrypted conversations" in the plan of M8.

## Styled text

Text goes out with `textProperties`, JSON as text: `{"styles": [{"start", "len", "st"}], "ver": 0}`. Places count UTF-16 units. It arrives with `msgType: "webchat"` and `content: {"action": "rtf",
"title": text, "params": the same JSON}`. **[live, 2026-12-27]**

`st` names one look or several, separated by commas: `b`, `i`, `u`, `s`; `c_db342e`, `c_f27806`, `c_f7b503`, `c_15a85f` for the four colours of the official client; `f_13` small, `f_18` and `f_20`
large; `lst_1` points and `lst_2` numbers in front of lines; `ind_10`… indents. **[agreed]** Semlz leaves out other colours, because they could make a text unreadable.

## Recognizing duplicates

The same message arrives several times: pushed, pulled from a queue, as a latest message, in the group history, and as the copy of what we
sent.

1. The same conversation and the same `msgId` are one message.
2. An outgoing one whose `cliMsgId` equals the `clientId` of a waiting row becomes that row and gives it its `msgId`.
3. An empty or `"0"` `msgId` identifies nothing; a message without any id is left out.
4. Never merge by content or time.
5. Two different `msgId` are never one message, not even with the same `cliMsgId`.

## Recalling

Arrives as a message of its own over the same ways as ordinary ones: `msgType` is `chat.undo`, and `content` is an object, or JSON as text,
that points to the original. **[agreed]** A deletion for everyone arrives the same way with `msgType` `chat.delete.everyone`; the official
client treats it exactly like a recall, so we read its `content` with the same fields. **[from the official client; the wire shape is not yet
confirmed against a captured event]**

| Field in `content` | Meaning |
|---|---|
| `globalMsgId` (also seen: `msgId`, `realMsgId`, `undoMsgId`, `srcMsgId`) | `msgId` of the original |
| `cliMsgId` (also seen: `clientId`) | `cliMsgId` of the original |

`globalMsgId` and `cliMsgId` are what the server uses **[live, 2026-12-27]**; the others are read in the order above, and 0 is skipped.

Semlz marks the original and keeps what it had said, on this computer only. A message that was recalled before it got here has nothing to
keep. Recalling does not count as unread.

`chat.delete` carries the array `content: [{globalDelMsgId, clientDelMsgId, type, actionType, uidFrom, uidTo}]`. `type` 1 or 3 is a single message, 2 or 4 a
whole conversation up to there. `uidFrom` wrote the message and `uidTo` got it, a person or a group; the entry around it says who deleted it. **[official client]**

- With `actionType` 1 a single message was deleted for everyone, by who wrote it or by an administrator. It is marked like a recalled one, and what it said is kept.
- Otherwise something was deleted on our side on another device. That is ignored, and nothing is deleted here.

**Recalling our own:** `POST {chat}/api/message/undo` with `toid, msgId, clientId, cliMsgIdUndo`; for groups `{group}/api/group/undomsg` with
`grid, visibility: 0, imei` as well. `cliMsgIdUndo` is the `cliMsgId` of the original. **[live for one person, 2026-12-27]** For how long that is
allowed: the official client hides the action once a message is older than `settings.chat.time_undomsg` seconds (default 300, i.e. 5 minutes);
whether the server itself refuses an older one is **[unclear]**. We offer it without a time limit and report it if the server refuses, so a longer
window the server may allow is not lost.

## Deleting on our side

`POST {chat}/api/message/delete` with `cliMsgId (new), msgs: [{cliMsgId, globalMsgId, ownerId, destId}], onlyMe: 1, toid, imei`; for groups
`{group}/api/group/deletemsg` uses `grid` and has no `imei`. **[live for one person, 2026-12-27]**

If it is deleted on another device, a `chat.delete` message tells: see above. Semlz ignores it: what is on this computer is only deleted when the user deletes it here.

## Messages that delete themselves

A conversation can have a lifetime, `/api/conv/autodelete/*` in the service `conversation`. It holds for messages sent from then on: whoever sends one repeats it as `ttl`, in ms, and the message
is over at `ts + ttl`. We remove it then, and do not take it in if it arrives later than that. It is not known how the server tells of a new lifetime, so the lifetimes are asked for again when a
message arrives with another one than its conversation has. Only reading the lifetimes has been tried with the real server; see the notes in the contract.

## Hidden conversations

`/api/hiddenconvers/*` keeps the list and the digits for all devices. The server goes on delivering their messages like all others, so hiding is up to the client. The digits arrive as an unsalted
MD5, which anyone with the list could undo at once: they keep out eyes, not attackers. They are never logged.

## Two boxes

An account can have a second box for conversations that matter less. The official clients call the two "Ưu tiên" and "Khác". Whether there are two is `archived_chat_status` in `/api/setting/me`, and
`/api/archivedchat/list` in the service `label` says which conversations are in the second one. **[live, 2026-12-27]** `/api/archivedchat/update` moves a conversation there or back. **[live, 2026-12-28]**
The list is said to stay while there is only one box, which `/api/setting/update` with `archivedChatStatus` decides. Other devices learn of changes by the control messages `archived_chat` and `my_settings`. **[one source]**

## Replying

`POST {chat}/api/message/quote` or `{group}/api/group/quote`. **[live for one person, 2026-12-27; groups after the notes of ctdozlite]**

Like a text message, plus `qmsgOwner` (who wrote the original), `qmsgId`, `qmsgCliId`, `qmsgType` (a number from [media.md](media.md)),
`qmsgTs`, `qmsg` (the original's text), and `qmsgAttach` (its `content` as JSON text) if the original is a picture or a file. Groups add
`language: "vi"`.

With a wrong `qmsgOwner` or `qmsgCliId` the server still accepts it, but phones show an ordinary message. So only messages with both ids can
be replied to.

Incoming messages have the field `quote`, an object or JSON as text: `globalMsgId, cliMsgId, ownerId, fromD` (name), `msg`, `ts, attach`.
`globalMsgId` may be `0`; then only `cliMsgId` is left. **[live, 2026-12-27]**

## Mentions in groups

`POST {group}/api/group/mention`, like a text message, plus `mentionInfo`: JSON text of an array of `{pos, uid, len, type}`. Position and length
count UTF-16 units and include the `@`. `uid: "-1", type: 1` mentions everyone; otherwise `type: 0`. When replying, the same field goes with
`quote`. **[agreed]** Incoming messages have the array `mentions` in the same form.

## Reactions

`POST {reaction}/api/message/reaction` with `{"react_list": [{"message": "<JSON text>", "clientId": ms}], "toid"}`; for groups
`/api/group/reaction` with `grid, imei`. The service is `reaction`, otherwise `https://reaction.chat.zalo.me`. **[live for one person, 2026-12-27]**

The JSON text: `{"rMsg": [{"gMsgID": <msgId>, "cMsgID": <cliMsgId>, "msgType": 1}], "rIcon", "rType", "source": 6}`. Both ids are numbers.

| | `rIcon` | `rType` |
|---|---|---|
| ❤️ | `/-heart` | 5 |
| 👍 | `/-strong` | 3 |
| 😆 | `:>` | 0 |
| 😮 | `:o` | 32 |
| 😭 | `:-(( `, with a space at the end | 2 |
| 😡 | `:-h` | 20 |
| Taken back | empty | -1 |

They arrive over the socket in the arrays `reacts` and `reactGroups` (cmd 612 as they happen, 610 and 611 from a queue). Each entry has
`uidFrom, idTo, dName, ts, msgId`, and `content` in the form above; `msgId` is the id of the reaction, not of the message. If `rIcon` is empty but
`rType` is 0 or more, look it up in the table. The first pull of 610 and 611 uses `lastId: null`. **[one source]**

Semlz keeps each person once per icon, so handling the same reaction again does not raise the count.

## Seen and typing

- Telling that we have seen: `POST {chat}/api/message/seenv2` or `{group}/api/group/seenv2` with `msgInfos` (JSON text) and `imei`. `msgInfos` is
  `{"data": [{cmi, gmi, si, di, mt, st: 0, at: 0, cmd: 0, ts}], "senderId" | "grid"}`: the sender's id of the message, the server's id, the
  sender, the group or `"0"`, `msgType`, the time. **[agreed]**
- Telling that we are typing: `…/api/message/typing` or `…/api/group/typing` with `toid, destType: 3, imei` or `grid, imei`. At most once every
  4 seconds. **[agreed]**
- Others have received or seen: cmd 502, arrays `delivereds` and `seens`. Each entry is an object or JSON as text. In `delivereds` it is
  `{msgId, realMsgId, deliveredUids[], seenUids[], seen, mSTs}`; the receivers are in `deliveredUids`, and it was seen if `seen` is not 0 or they
  are in `seenUids`. In `seens` it is `{idTo, msgId, realMsgId}`, where `idTo` is who has seen it. **[live, 2026-12-27]** `realMsgId` may be "0";
  then `msgId` counts. Another source has the person in `uidFrom`, a time in `ts`, and sub 2 meaning seen even within `delivereds`; Semlz reads
  both. Nothing comes about "seen" unless both sides have it switched on.
- In groups: cmd 522, arrays `delivereds` as above and `groupSeens` with `{groupId, msgId, seenUids[]}`. `msgId` is the latest message those people have seen; everything before it counts as
  seen as well. **[live, 2026-12-27]** Semlz keeps for everyone how far they have got.
- Others are typing: `data.actions[]` with `act_type: "typing"`. `data` is the text `"uid":"…", "ts": "…", "isPC":0`, which is JSON without its
  braces **[live, 2026-12-27]**, and has a `gid` in groups **[unclear for groups]**.
