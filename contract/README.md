# Contract with the server

Every HTTP request and every kind of WebSocket frame has a sample file here: what is sent, what comes back, error codes, and what to watch out for. For a new function or
a fix, read the sample first; there is no need to read logs or to work out the answers again.

- `http/<service>/<path>.json`: the services are named as in `zpw_service_map_v3`.
- `socket/<cmd>-<sub>.json`: `sent` is the frame we send, `received` the one we get.
- `pages/`: pages that the service draws for some messages, such as bank accounts; shortened, with invented values.
- [docs/protocol](../docs/protocol/README.md) explains the encryption, signing in and the meaning; here is the exact form.

## Reading a sample

| Part | Meaning |
|---|---|
| `what` | What it is for |
| `seen` | When a real answer was recorded; `null` if never, and then `notes` tells where the sample comes from |
| `request.params`, `sent.body` | Before they are encrypted |
| `response`, `received` | After they were decrypted. `response` is the `data` inside all envelopes |
| `errors` | Error code → meaning |

Every value that could tell who or what was replaced before it was written to disk:

| In a sample | Originally |
|---|---|
| `<text 12>` | Text of 12 characters |
| `1000000000000000012` | An id or a large number, with as many digits. The same number within one recording is the same thing |
| `1700000000123`, `1700000123` | A time in ms or seconds |
| `https://x.zdn.vn/x.jpg` | An address, of which only the main domain and the ending are kept |

Numbers up to 999 and the names of fields are kept. Lists only keep one entry of each kind, with every field that was seen, so an entry may have more fields than a real
one.

## Recording more, or again

On a copy of the data folder, while the application is closed:

```bash
cargo build --release -p im-engine --features record --examples
SEMLZ_RECORD=rec look DATA semlz 15              # queues and lists; only reads
SEMLZ_RECORD=rec try_out DATA semlz "text" FILE… # sends to one's own notes
SEMLZ_RECORD=rec ask DATA semlz questions.json   # any address that the code does not use yet
python3 tools/contract.py take rec               # takes the recordings over
python3 tools/contract.py index                  # writes the index again
```

Then fill in `what` for new files. `tools/contract.py check` runs in `tools/check.sh` and CI. It fails if the code uses an address without a sample, if a sample looks as if it
held real data, or if the index is old. `crates/im-chat/tests/contract.rs` reads these samples with the code of Semlz.

## Index

<!-- index -->

### HTTP, service `ai_features`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [POST /api/aifeatures/translate/v1/manual](http/ai_features/aifeatures.translate.v1.manual.json) | Translates a text | 2026-12-28 | [translate.rs](../crates/im-chat/src/translate.rs) |
| [POST /api/aifeatures/voice2text](http/ai_features/aifeatures.voice2text.json) | Turns a voice message into text | 2026-12-27 | [voice.rs](../crates/im-chat/src/voice.rs) |

### HTTP, service `alias`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/alias/list](http/alias/alias.list.json) | The names that we gave to friends | 2026-12-27 | [people.rs](../crates/im-contacts/src/people.rs) |
| [GET /api/alias/remove](http/alias/alias.remove.json) | Takes that name away | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [GET /api/alias/update](http/alias/alias.update.json) | Gives a friend a name that only we see | no | [people.rs](../crates/im-contacts/src/people.rs) |

### HTTP, service `auth`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/login/getCaptcha](http/auth/login.getCaptcha.json) | A picture with letters that only a person can read, for signing in with a password | 2026-12-28 | [password.rs](../crates/im-auth/src/password.rs) |
| [GET /api/login/getLoginInfo](http/auth/login.getLoginInfo.json) | Session key, list of servers, configuration | 2026-12-27 | [info.rs](../crates/im-auth/src/info.rs) |
| [POST /api/login/loginByPasswv2](http/auth/login.loginByPasswv2.json) | Signs in with phone number and password | 2026-12-28 | [password.rs](../crates/im-auth/src/password.rs) |
| [GET /api/login/loginByResetPwd](http/auth/login.loginByResetPwd.json) | The last step for a forgotten password: sets a new one and signs in | no | [forgotten.rs](../crates/im-auth/src/forgotten.rs) |
| [GET /api/login/reqqr](http/auth/login.reqqr.json) | Asks for a QR code to sign in | no | [qr.rs](../crates/im-auth/src/qr.rs) |
| [GET /api/register/validateActiveCode](http/auth/register.validateActiveCode.json) | The second step for a forgotten password: the code from the message | no | [forgotten.rs](../crates/im-auth/src/forgotten.rs) |
| [GET /api/register/verifyPhone](http/auth/register.verifyPhone.json) | The first step for a forgotten password: whether there is an account with this number | no | [forgotten.rs](../crates/im-auth/src/forgotten.rs) |
| [GET /api/setting/me](http/auth/setting.me.json) | Settings of the account, for all of its devices | 2026-12-27 | [settings.rs](../crates/im-auth/src/settings.rs), [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/setting/update](http/auth/setting.update.json) | Changes settings of the account | 2026-12-27 | [settings.rs](../crates/im-auth/src/settings.rs), [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |

### HTTP, service `backuppcmobile`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [POST /api/backuppc2mb/upload](http/backuppcmobile/backuppc2mb.upload.json) | Takes a piece of a backup that the phone is to restore | 2026-12-28 | [phone_backup.rs](../crates/im-chat/src/phone_backup.rs) |

### HTTP, service `chat`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [POST /api/message/delete](http/chat/message.delete.json) | Deletes messages on our side | 2026-12-27 | [remove.rs](../crates/im-chat/src/remove.rs) |
| [POST /api/message/getStatusMsg](http/chat/message.getStatusMsg.json) | Up to where messages were received and seen | 2026-12-28 | not used yet |
| [POST /api/message/link](http/chat/message.link.json) | Sends words with a link and what is behind it | 2026-12-28 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/multi_undo](http/chat/message.multi_undo.json) | Recalls several messages at once | 2026-12-28 | [remove.rs](../crates/im-chat/src/remove.rs) |
| [POST /api/message/quote](http/chat/message.quote.json) | Replies to a message | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/seenv2](http/chat/message.seenv2.json) | Tells that we have seen a message | no | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [POST /api/message/sms](http/chat/message.sms.json) | Sends text to one person | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/sticker](http/chat/message.sticker.json) | Sends a sticker to one person | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/typing](http/chat/message.typing.json) | Tells that we are typing | no | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [POST /api/message/undo](http/chat/message.undo.json) | Recalls a message of ours for everyone | 2026-12-27 | [remove.rs](../crates/im-chat/src/remove.rs) |
| [GET /api/preloadconvers/get-last-seen](http/chat/preloadconvers.get-last-seen.json) | Up to where we have read, as the service knows it | 2026-12-28 | not used yet |

### HTTP, service `chat_e2e`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [POST /api/e2ee/pc/message/file](http/chat_e2e/e2ee.pc.message.file.json) | Sends a file of an encrypted conversation | no | [encrypted.rs](../crates/im-chat/src/encrypted.rs) |
| [POST /api/e2ee/pc/message/forward](http/chat_e2e/e2ee.pc.message.forward.json) | Sends a film of an encrypted conversation | no | [encrypted.rs](../crates/im-chat/src/encrypted.rs) |
| [POST /api/e2ee/pc/message/gif](http/chat_e2e/e2ee.pc.message.gif.json) | Sends a moving picture of an encrypted conversation | no | [encrypted.rs](../crates/im-chat/src/encrypted.rs) |
| [POST /api/e2ee/pc/message/link](http/chat_e2e/e2ee.pc.message.link.json) | Sends a link of an encrypted conversation | no | [encrypted.rs](../crates/im-chat/src/encrypted.rs) |
| [POST /api/e2ee/pc/message/multi_undo](http/chat_e2e/e2ee.pc.message.multi_undo.json) | Takes back several messages of an encrypted conversation | no | [remove.rs](../crates/im-chat/src/remove.rs) |
| [POST /api/e2ee/pc/message/photo](http/chat_e2e/e2ee.pc.message.photo.json) | Sends a picture of an encrypted conversation | no | [encrypted.rs](../crates/im-chat/src/encrypted.rs) |
| [POST /api/e2ee/pc/message/quote](http/chat_e2e/e2ee.pc.message.quote.json) | Sends an answer in an encrypted conversation, sealed once for each device | no | [encrypted.rs](../crates/im-chat/src/encrypted.rs) |
| [POST /api/e2ee/pc/message/sms](http/chat_e2e/e2ee.pc.message.sms.json) | Sends a text of an encrypted conversation, sealed once for each device | no | [encrypted.rs](../crates/im-chat/src/encrypted.rs) |
| [POST /api/e2ee/pc/message/sticker](http/chat_e2e/e2ee.pc.message.sticker.json) | Sends a sticker of an encrypted conversation | no | [encrypted.rs](../crates/im-chat/src/encrypted.rs) |
| [POST /api/e2ee/pc/message/undo](http/chat_e2e/e2ee.pc.message.undo.json) | Takes back a message of an encrypted conversation | no | [remove.rs](../crates/im-chat/src/remove.rs) |

### HTTP, service `conversation`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [POST /api/conv/addUnreadMark](http/conversation/conv.addUnreadMark.json) | Marks conversations as unread by hand | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/conv/autodelete/getConvers](http/conversation/conv.autodelete.getConvers.json) | Conversations whose messages delete themselves | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/conv/autodelete/updateConvers](http/conversation/conv.autodelete.updateConvers.json) | Sets how long new messages of a conversation stay | no | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/conv/getUnreadMark](http/conversation/conv.getUnreadMark.json) | Conversations marked as unread by hand | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/conv/removeUnreadMark](http/conversation/conv.removeUnreadMark.json) | Takes marks away | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/hiddenconvers/add-remove](http/conversation/hiddenconvers.add-remove.json) | Hides conversations, or shows them again | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/hiddenconvers/get-all](http/conversation/hiddenconvers.get-all.json) | Hidden conversations and their PIN | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/hiddenconvers/reset](http/conversation/hiddenconvers.reset.json) | Forgets the PIN of hidden conversations | 2026-12-28 | not used yet |
| [GET /api/hiddenconvers/update-pin](http/conversation/hiddenconvers.update-pin.json) | Chooses the PIN for hidden conversations | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/pinconvers/list](http/conversation/pinconvers.list.json) | Pinned conversations | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/pinconvers/updatev2](http/conversation/pinconvers.updatev2.json) | Pins or unpins a conversation | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/preloadconvers/get-last-msgs](http/conversation/preloadconvers.get-last-msgs.json) | The latest message of every conversation | 2026-12-27 | [history.rs](../crates/im-chat/src/history.rs) |

### HTTP, service `file`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [POST /api/group/asyncfile/msg](http/file/group.asyncfile.msg.json) | Sends an uploaded file to a group | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/asyncfile/upload](http/file/group.asyncfile.upload.json) | Uploads a file for a group | 2026-12-27 | not used yet |
| [POST /api/group/forward](http/file/group.forward.json) | Sends a recording to a group, or passes one on | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/gif](http/file/group.gif.json) | Sends a moving picture by its address to a group | 2026-12-28 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/mforward](http/file/group.mforward.json) | Passes a message on to several groups at once | 2026-12-28 | not used yet |
| [POST /api/group/photo_original/send](http/file/group.photo_original.send.json) | Sends an uploaded picture to a group | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/photo_original/upload](http/file/group.photo_original.upload.json) | Uploads a picture for a group | 2026-12-27 | not used yet |
| [POST /api/group/upavatar](http/file/group.upavatar.json) | Gives a group another picture | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/voice/upload](http/file/group.voice.upload.json) | Uploads a recording for a group | 2026-12-27 | not used yet |
| [POST /api/message/asyncfile/msg](http/file/message.asyncfile.msg.json) | Sends an uploaded file | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/asyncfile/upload](http/file/message.asyncfile.upload.json) | Uploads a file, piece by piece | 2026-12-27 | [upload.rs](../crates/im-media/src/upload.rs) |
| [GET /api/message/cancel_pull_mobile_msg](http/file/message.cancel_pull_mobile_msg.json) | Gives up asking a phone with Android | no | [android.rs](../crates/im-chat/src/android.rs) |
| [GET /api/message/delete_snapshot_mobile_msg](http/file/message.delete_snapshot_mobile_msg.json) | Says that the archive of the phone is not needed any more | no | [android.rs](../crates/im-chat/src/android.rs) |
| [POST /api/message/forward](http/file/message.forward.json) | Sends a recording, a video or a contact card by its address | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/gif](http/file/message.gif.json) | Sends a moving picture by its address | 2026-12-28 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/mforward](http/file/message.mforward.json) | Sends text to several people at once | 2026-12-27 | not used yet |
| [GET /api/message/parselink](http/file/message.parselink.json) | Tells what is behind a link | 2026-12-28 | [links.rs](../crates/im-chat/src/links.rs) |
| [POST /api/message/photo_original/send](http/file/message.photo_original.send.json) | Sends an uploaded picture | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/photo_original/upload](http/file/message.photo_original.upload.json) | Uploads a picture, piece by piece | 2026-12-27 | [upload.rs](../crates/im-media/src/upload.rs) |
| [GET /api/message/pull_mobile_msg](http/file/message.pull_mobile_msg.json) | Asks a phone with Android for everything it has | no | [android.rs](../crates/im-chat/src/android.rs) |
| [POST /api/message/scanurl](http/file/message.scanurl.json) | Whether a page is known to be dangerous | 2026-12-28 | not used yet |
| [POST /api/message/voice/upload](http/file/message.voice.upload.json) | Uploads a recording | 2026-12-27 | not used yet |
| [POST /api/profile/upavatar](http/file/profile.upavatar.json) | Changes our own picture | 2026-12-28 | [own.rs](../crates/im-contacts/src/own.rs) |

### HTTP, service `friend`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [POST /api/friend/accept](http/friend/friend.accept.json) | Accepts a request | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [POST /api/friend/block](http/friend/friend.block.json) | Blocks the messages of someone | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [GET /api/friend/blocklistv2](http/friend/friend.blocklistv2.json) | Whom we have blocked, with their profiles | 2026-12-28 | not used yet |
| [POST /api/friend/context/multiget](http/friend/friend.context.multiget.json) | What somebody is to us | 2026-12-28 | not used yet |
| [POST /api/friend/feed/block](http/friend/friend.feed.block.json) | Hides what we post from somebody, or no longer | 2026-12-28 | not used yet |
| [POST /api/friend/group/related](http/friend/friend.group.related.json) | Groups that someone is in as well | 2026-12-27 | [people.rs](../crates/im-contacts/src/people.rs) |
| [GET /api/friend/last-read-contact-tab](http/friend/friend.last-read-contact-tab.json) | When we looked at the requests of friends last | 2026-12-28 | not used yet |
| [POST /api/friend/mget-qr](http/friend/friend.mget-qr.json) | Addresses of the codes that lead to people, for contact cards | 2026-12-27 | [lib.rs](../crates/im-contacts/src/lib.rs) |
| [GET /api/friend/profile/get](http/friend/friend.profile.get.json) | Finds someone by their phone number | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [GET /api/friend/profile/multiget](http/friend/friend.profile.multiget.json) | Finds several people by their phone numbers at once | 2026-12-28 | not used yet |
| [POST /api/friend/read-contact-tab](http/friend/friend.read-contact-tab.json) | Says that we have looked at them | 2026-12-28 | not used yet |
| [GET /api/friend/recommendsv2/list](http/friend/friend.recommendsv2.list.json) | Requests by others, and suggested friends | 2026-12-27 | [people.rs](../crates/im-contacts/src/people.rs) |
| [POST /api/friend/recommendsv2/remove](http/friend/friend.recommendsv2.remove.json) | Someone who was suggested is not to be suggested again | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [POST /api/friend/reject](http/friend/friend.reject.json) | Declines a request | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [POST /api/friend/remove](http/friend/friend.remove.json) | Ends a friendship | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [GET /api/friend/reqstatus](http/friend/friend.reqstatus.json) | How we stand with someone | 2026-12-27 | not used yet |
| [GET /api/friend/requested/list](http/friend/friend.requested.list.json) | Requests to become friends that we sent | 2026-12-27 | [people.rs](../crates/im-contacts/src/people.rs) |
| [POST /api/friend/sendreq](http/friend/friend.sendreq.json) | Asks someone to become a friend | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [POST /api/friend/unblock](http/friend/friend.unblock.json) | Takes them again | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [POST /api/friend/undo](http/friend/friend.undo.json) | Takes back a request that we sent | no | [people.rs](../crates/im-contacts/src/people.rs) |

### HTTP, service `friend_board`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/friendboard/create](http/friend_board/friendboard.create.json) | Pins a message for two people, or in one's own notes | 2026-12-27 | [pins.rs](../crates/im-chat/src/pins.rs) |
| [GET /api/friendboard/list](http/friend_board/friendboard.list.json) | Pinned messages of two people, or of one's own notes | 2026-12-27 | [pins.rs](../crates/im-chat/src/pins.rs) |
| [GET /api/friendboard/multi_unpin](http/friend_board/friendboard.multi_unpin.json) | Releases pinned messages of two people | 2026-12-27 | [pins.rs](../crates/im-chat/src/pins.rs) |

### HTTP, service `group`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/group/admins/add](http/group/group.admins.add.json) | Makes people deputies | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/admins/remove](http/group/group.admins.remove.json) | Makes deputies ordinary members again | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/blockedmems/add](http/group/group.blockedmems.add.json) | Keeps members from joining a group again | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/blockedmems/list](http/group/group.blockedmems.list.json) | Those who may not join a group again | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/blockedmems/remove](http/group/group.blockedmems.remove.json) | Lets people join a group again | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/change-owner](http/group/group.change-owner.json) | Makes someone else the owner | no | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/create/v2](http/group/group.create.v2.json) | Creates a group | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/deletemsg](http/group/group.deletemsg.json) | Deletes messages of a group on our side | no | [remove.rs](../crates/im-chat/src/remove.rs) |
| [POST /api/group/disperse](http/group/group.disperse.json) | Ends a group for everyone | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/getStatusMsg](http/group/group.getStatusMsg.json) | Up to where messages of a group were received and seen | 2026-12-28 | not used yet |
| [GET /api/group/getlg/v4](http/group/group.getlg.v4.json) | Ids and versions of the groups we are in | 2026-12-27 | [lib.rs](../crates/im-contacts/src/lib.rs) |
| [POST /api/group/getmg-v2](http/group/group.getmg-v2.json) | Details of groups | 2026-12-27 | [groups.rs](../crates/im-contacts/src/groups.rs), [lib.rs](../crates/im-contacts/src/lib.rs) |
| [GET /api/group/history](http/group/group.history.json) | Older messages of a group | no | not used yet |
| [GET /api/group/inv-box/join](http/group/group.inv-box.join.json) | Says yes to an invitation into a group | no | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/inv-box/list](http/group/group.inv-box.list.json) | Groups that others want us in | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/inv-box/mdel-inv](http/group/group.inv-box.mdel-inv.json) | Says no to invitations into groups | no | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/invite/v2](http/group/group.invite.v2.json) | Adds people to a group | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/kickout](http/group/group.kickout.json) | Removes people from a group | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/leave](http/group/group.leave.json) | Leaves a group | no | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/link/detail](http/group/group.link.detail.json) | The link for joining a group, if there is one | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/link/disable](http/group/group.link.disable.json) | Switches the link for joining off | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/link/ginfo](http/group/group.link.ginfo.json) | What a group is like that a link leads to | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/link/join](http/group/group.link.join.json) | Joins a group with a link | no | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/link/new](http/group/group.link.new.json) | Makes a link for joining a group | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/mention](http/group/group.mention.json) | Sends text that mentions someone to a group | 2026-12-28 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/multi_undomsg](http/group/group.multi_undomsg.json) | Recalls several messages of a group at once | 2026-12-28 | [remove.rs](../crates/im-chat/src/remove.rs) |
| [GET /api/group/pending-mems/list](http/group/group.pending-mems.list.json) | Those who wait to be let into a group | no | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/pending-mems/review](http/group/group.pending-mems.review.json) | Lets someone into a group, or not | no | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [GET /api/group/quota/community](http/group/group.quota.community.json) | Whether a group can become a community | 2026-12-28 | not used yet |
| [POST /api/group/quote](http/group/group.quote.json) | Replies to a message in a group | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/seenv2](http/group/group.seenv2.json) | Tells a group that we have seen a message | 2026-12-27 | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [POST /api/group/sendlink](http/group/group.sendlink.json) | Sends words with a link and what is behind it to a group | 2026-12-28 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/sendmsg](http/group/group.sendmsg.json) | Sends text to a group | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [GET /api/group/setting/update](http/group/group.setting.update.json) | Changes what members of a group may do | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/sticker](http/group/group.sticker.json) | Sends a sticker to a group | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/typing](http/group/group.typing.json) | Tells a group that we are typing | 2026-12-27 | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [POST /api/group/undomsg](http/group/group.undomsg.json) | Recalls a message of ours in a group | 2026-12-27 | [remove.rs](../crates/im-chat/src/remove.rs) |
| [POST /api/group/updateinfo](http/group/group.updateinfo.json) | Gives a group another name | 2026-12-28 | [groups.rs](../crates/im-contacts/src/groups.rs) |
| [POST /api/group/userctx/multiget](http/group/group.userctx.multiget.json) | What a group is to us | 2026-12-28 | not used yet |
| [POST /api/poll/create](http/group/poll.create.json) | Asks a group a question | 2026-12-27 | [board.rs](../crates/im-chat/src/board.rs) |
| [POST /api/poll/detail](http/group/poll.detail.json) | A poll with its answers and who chose them | 2026-12-27 | [board.rs](../crates/im-chat/src/board.rs) |
| [POST /api/poll/end](http/group/poll.end.json) | Closes a poll for good | 2026-12-27 | [board.rs](../crates/im-chat/src/board.rs) |
| [GET /api/poll/option/add](http/group/poll.option.add.json) | Adds answers to a poll | 2026-12-27 | [board.rs](../crates/im-chat/src/board.rs) |
| [POST /api/poll/share](http/group/poll.share.json) | Shows a poll in its group again | 2026-12-28 | [board.rs](../crates/im-chat/src/board.rs) |
| [GET /api/poll/vote](http/group/poll.vote.json) | Chooses answers of a poll | 2026-12-27 | [board.rs](../crates/im-chat/src/board.rs) |

### HTTP, service `group_board`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/board/list](http/group_board/board.list.json) | Polls and notes of a group | 2026-12-27 | [board.rs](../crates/im-chat/src/board.rs) |
| [GET /api/board/listReminder](http/group_board/board.listReminder.json) | Reminders of a group | no | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [GET /api/board/multi_unpin](http/group_board/board.multi_unpin.json) | Releases pinned messages of a group | 2026-12-27 | [pins.rs](../crates/im-chat/src/pins.rs) |
| [POST /api/board/oneone/create](http/group_board/board.oneone.create.json) | Makes a reminder for two people | 2026-12-27 | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [GET /api/board/oneone/list](http/group_board/board.oneone.list.json) | Reminders of a conversation of two | 2026-12-27 | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [POST /api/board/oneone/remove](http/group_board/board.oneone.remove.json) | Removes a reminder of two people | 2026-12-27 | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [POST /api/board/oneone/update](http/group_board/board.oneone.update.json) | Changes a reminder between two people | no | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [GET /api/board/pin/list](http/group_board/board.pin.list.json) | Pinned messages of a group | 2026-12-27 | [pins.rs](../crates/im-chat/src/pins.rs) |
| [POST /api/board/pin/update](http/group_board/board.pin.update.json) | Puts what is pinned in a group into another order | 2026-12-28 | [pins.rs](../crates/im-chat/src/pins.rs) |
| [GET /api/board/pinv2](http/group_board/board.pinv2.json) | Pins a note or a poll of a group | 2026-12-28 | [pins.rs](../crates/im-chat/src/pins.rs) |
| [POST /api/board/topic/createv2](http/group_board/board.topic.createv2.json) | Writes a note for a group, or a reminder, or pins a message | 2026-12-27 | [board.rs](../crates/im-chat/src/board.rs), [pins.rs](../crates/im-chat/src/pins.rs), [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [GET /api/board/topic/getReminder](http/group_board/board.topic.getReminder.json) | One reminder of a group | 2026-12-28 | not used yet |
| [GET /api/board/topic/listResponseEvent](http/group_board/board.topic.listResponseEvent.json) | Who comes to what a group is reminded of, and who does not | 2026-12-28 | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [POST /api/board/topic/remove](http/group_board/board.topic.remove.json) | Removes a note or a reminder of a group | 2026-12-27 | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [POST /api/board/topic/updateEventResponse](http/group_board/board.topic.updateEventResponse.json) | Says whether we come to what a group is reminded of | 2026-12-28 | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [POST /api/board/topic/updatev2](http/group_board/board.topic.updatev2.json) | Changes a note of a group | 2026-12-27 | [board.rs](../crates/im-chat/src/board.rs), [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [GET /api/board/unpinv2](http/group_board/board.unpinv2.json) | Releases one thing that is pinned | 2026-12-28 | [pins.rs](../crates/im-chat/src/pins.rs) |

### HTTP, service `group_cloud_message`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/cm/getrecentv2](http/group_cloud_message/cm.getrecentv2.json) | The latest messages of a group, kept by the server | no | not used yet |

### HTTP, service `label`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/archivedchat/list](http/label/archivedchat.list.json) | Archived conversations | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/archivedchat/update](http/label/archivedchat.update.json) | Puts conversations into the box "Other" or takes them out | 2026-12-28 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/convlabel/get](http/label/convlabel.get.json) | Labels and their conversations | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/convlabel/update](http/label/convlabel.update.json) | Saves all labels | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |

### HTTP, service `media_store`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/mediastore/list](http/media_store/mediastore.list.json) | Files and links that were sent to a group | 2027-01-01 | [shared.rs](../crates/im-chat/src/shared.rs) |

### HTTP, service `profile`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/gid/decrypt](http/profile/gid.decrypt.json) | Turns ids that the phone uses back into the usual ones | 2026-12-27 | [phone_backup.rs](../crates/im-chat/src/phone_backup.rs), [transfer.rs](../crates/im-chat/src/transfer.rs) |
| [GET /api/gid/encrypt](http/profile/gid.encrypt.json) | Turns the usual ids into those that the phone uses | 2026-12-28 | [phone_backup.rs](../crates/im-chat/src/phone_backup.rs) |
| [GET /api/social/avatar-list](http/profile/social.avatar-list.json) | Our own pictures, the present one first | 2026-12-28 | [own.rs](../crates/im-contacts/src/own.rs) |
| [GET /api/social/del-avatars](http/profile/social.del-avatars.json) | Deletes some of our pictures for good | 2026-12-28 | [own.rs](../crates/im-contacts/src/own.rs) |
| [POST /api/social/friend/get-bizacc](http/profile/social.friend.get-bizacc.json) | What business account somebody has | 2026-12-28 | not used yet |
| [GET /api/social/friend/getfriends](http/profile/social.friend.getfriends.json) | The list of friends | 2026-12-27 | [lib.rs](../crates/im-contacts/src/lib.rs) |
| [POST /api/social/friend/getminiprofiles](http/profile/social.friend.getminiprofiles.json) | Names, pictures and kinds of several people at once | 2026-12-28 | not used yet |
| [POST /api/social/friend/getprofiles/v2](http/profile/social.friend.getprofiles.v2.json) | Profiles of some people | 2026-12-27 | [people.rs](../crates/im-contacts/src/people.rs) |
| [GET /api/social/friend/phonebook/v2](http/profile/social.friend.phonebook.v2.json) | Friends out of the phone's contacts | 2026-12-28 | not used yet |
| [POST /api/social/group/members](http/profile/social.group.members.json) | Names and pictures of members of a group | 2026-12-27 | [lib.rs](../crates/im-contacts/src/lib.rs) |
| [POST /api/social/oa/block](http/profile/social.oa.block.json) | No longer wants messages of an official account | 2026-12-28 | [people.rs](../crates/im-contacts/src/people.rs) |
| [POST /api/social/oa/unblock](http/profile/social.oa.unblock.json) | Wants them again | 2026-12-28 | [people.rs](../crates/im-contacts/src/people.rs) |
| [POST /api/social/profile/avatar-url](http/profile/social.profile.avatar-url.json) | The pictures of several people at once | 2026-12-28 | not used yet |
| [GET /api/social/profile/avatar](http/profile/social.profile.avatar.json) | The large picture of a person | no | [people.rs](../crates/im-contacts/src/people.rs) |
| [GET /api/social/profile/deactive](http/profile/social.profile.deactive.json) | Says that we are gone | 2026-12-28 | not used yet |
| [GET /api/social/profile/extra](http/profile/social.profile.extra.json) | What we share with somebody: groups and pictures | 2026-12-28 | not used yet |
| [GET /api/social/profile/getmute](http/profile/social.profile.getmute.json) | Silenced conversations | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/social/profile/getrank](http/profile/social.profile.getrank.json) | A mark of the service for somebody | 2026-12-28 | not used yet |
| [GET /api/social/profile/lastOnline](http/profile/social.profile.lastOnline.json) | When somebody was here last | 2026-12-28 | not used yet |
| [GET /api/social/profile/me-v2](http/profile/social.profile.me-v2.json) | Our own profile | 2026-12-27 | [own.rs](../crates/im-contacts/src/own.rs) |
| [GET /api/social/profile/ping](http/profile/social.profile.ping.json) | Says that we are here | 2026-12-28 | not used yet |
| [POST /api/social/profile/setmute](http/profile/social.profile.setmute.json) | Silences a conversation, or no longer | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/social/profile/status](http/profile/social.profile.status.json) | Changes the few words about us | 2026-12-27 | [own.rs](../crates/im-contacts/src/own.rs) |
| [POST /api/social/profile/update](http/profile/social.profile.update.json) | Changes our name, birthday and gender | 2026-12-27 | [own.rs](../crates/im-contacts/src/own.rs) |
| [GET /api/social/profile/verification/status](http/profile/social.profile.verification.status.json) | Whether our account was verified | 2026-12-28 | not used yet |
| [GET /api/social/reuse-avatar](http/profile/social.reuse-avatar.json) | Takes one of our earlier pictures again | 2026-12-28 | [own.rs](../crates/im-contacts/src/own.rs) |

### HTTP, service `quick_message`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/quickmessage/create](http/quick_message/quickmessage.create.json) | Prepares a text | 2026-12-27 | [quick.rs](../crates/im-chat/src/quick.rs) |
| [GET /api/quickmessage/delete](http/quick_message/quickmessage.delete.json) | Removes prepared texts | 2026-12-27 | [quick.rs](../crates/im-chat/src/quick.rs) |
| [GET /api/quickmessage/list](http/quick_message/quickmessage.list.json) | Texts that the user has prepared | 2026-12-27 | [quick.rs](../crates/im-chat/src/quick.rs) |
| [GET /api/quickmessage/update](http/quick_message/quickmessage.update.json) | Changes a prepared text | 2026-12-27 | [quick.rs](../crates/im-chat/src/quick.rs) |

### HTTP, service `reaction`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [POST /api/group/reaction](http/reaction/group.reaction.json) | Reacts in a group, or takes it back | 2026-12-27 | [reactions.rs](../crates/im-chat/src/reactions.rs) |
| [POST /api/message/reaction](http/reaction/message.reaction.json) | Reacts, or takes it back | 2026-12-27 | [reactions.rs](../crates/im-chat/src/reactions.rs) |

### HTTP, service `sticker`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/message/giphy/cates](http/sticker/message.giphy.cates.json) | Words under which moving pictures are offered | 2027-01-01 | [gifs.rs](../crates/im-chat/src/gifs.rs) |
| [GET /api/message/giphy/search](http/sticker/message.giphy.search.json) | Finds moving pictures by words | 2026-12-28 | [gifs.rs](../crates/im-chat/src/gifs.rs) |
| [GET /api/message/giphy/trending](http/sticker/message.giphy.trending.json) | The moving pictures that are popular | 2026-12-28 | [gifs.rs](../crates/im-chat/src/gifs.rs) |
| [GET /api/message/sticker/category/list/v2](http/sticker/message.sticker.category.list.v2.json) | Sticker packs | 2026-12-27 | [stickers.rs](../crates/im-chat/src/stickers.rs) |
| [GET /api/message/sticker/category/sticker_detail](http/sticker/message.sticker.category.sticker_detail.json) | Details of stickers | 2026-12-27 | [stickers.rs](../crates/im-chat/src/stickers.rs) |
| [GET /api/message/sticker/personalized/list](http/sticker/message.sticker.personalized.list.json) | Sticker packs of the account | 2026-12-27 | [stickers.rs](../crates/im-chat/src/stickers.rs) |
| [GET /api/message/sticker/search](http/sticker/message.sticker.search.json) | Finds stickers by words | 2026-12-27 | [stickers.rs](../crates/im-chat/src/stickers.rs) |
| [GET /api/message/sticker/suggest/keywords](http/sticker/message.sticker.suggest.keywords.json) | The words that there are fitting stickers for | 2026-12-28 | not used yet |
| [GET /api/message/sticker/suggest/stickers](http/sticker/message.sticker.suggest.stickers.json) | A few stickers that fit one of these words | 2026-12-28 | not used yet |

### HTTP, service `voice_call`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [GET /api/voicecall/answer](http/voice_call/voicecall.answer.json) | Picks up, or declines | 2026-12-28 | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/answerack](http/voice_call/voicecall.answerack.json) | Tells whoever picked up that we know | 2026-12-28 | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/cancel](http/voice_call/voicecall.cancel.json) | Gives up before anybody has picked up | no | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/conf](http/voice_call/voicecall.conf.json) | Tells the other side whether they can see and hear us | no | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/endcall](http/voice_call/voicecall.endcall.json) | Hangs up | 2026-12-28 | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/group/adduser](http/voice_call/voicecall.group.adduser.json) | Asks further people into the call of a group that goes on | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/group/answer](http/voice_call/voicecall.group.answer.json) | Goes into the call of a group, or declines | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/group/broadcast](http/voice_call/voicecall.group.broadcast.json) | Tells the others in the call of a group that our microphone or camera is on or off | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/group/cancel](http/voice_call/voicecall.group.cancel.json) | Gives up the call of a group before anybody has come | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/group/endcall](http/voice_call/voicecall.group.endcall.json) | Leaves the call of a group | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/group/finish](http/voice_call/voicecall.group.finish.json) | Tells how the call of a group went, from whoever has begun it | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/group/ping](http/voice_call/voicecall.group.ping.json) | Tells the service that we are still in the call of a group | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/group/request](http/voice_call/voicecall.group.request.json) | Lets the call of a group ring at those who were chosen | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/group/requestcall](http/voice_call/voicecall.group.requestcall.json) | Asks for a call in a group, before anything rings | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/group/ringring](http/voice_call/voicecall.group.ringring.json) | Tells a group that its call rings here | no | [rooms.rs](../crates/im-chat/src/rooms.rs) |
| [GET /api/voicecall/holdreq](http/voice_call/voicecall.holdreq.json) | Puts a call on hold | no | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/logendcall](http/voice_call/voicecall.logendcall.json) | Tells the service how a call went | no | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/request](http/voice_call/voicecall.request.json) | Lets the call ring | 2026-12-28 | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/requestaudio2video](http/voice_call/voicecall.requestaudio2video.json) | Turns a call without pictures into one with them, or agrees when the other side does | no | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/requestcall](http/voice_call/voicecall.requestcall.json) | Asks for a call, without letting it ring | 2026-12-28 | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/requestsharescreen](http/voice_call/voicecall.requestsharescreen.json) | Tells the other side that a screen begins to be shown, or ends | no | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/ringring](http/voice_call/voicecall.ringring.json) | Tells the caller that it rings | 2026-12-28 | [calls.rs](../crates/im-chat/src/calls.rs) |
| [GET /api/voicecall/unholdreq](http/voice_call/voicecall.unholdreq.json) | Goes on with a call that was on hold | no | [calls.rs](../crates/im-chat/src/calls.rs) |

### HTTP, service `zwid`

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [POST /api/znoise](http/zwid/znoise.json) | Turns the numbers of phones with Android into ids | 2026-12-27 | [android.rs](../crates/im-chat/src/android.rs) |

### WebSocket frames

| Sample | What for | Seen for real | Code |
|---|---|---|---|
| [0001-1](socket/0001-1.json) | The first frame: the connection's key and its queues | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0002-1](socket/0002-1.json) | Heartbeat, sent by us | no | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0501-0](socket/0501-0.json) | New messages of conversations of two | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0502-0](socket/0502-0.json) | The other side has received or seen something | 2026-12-27 | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [0510-1](socket/0510-1.json) | Missed messages of conversations of two | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0511-1](socket/0511-1.json) | Missed messages of groups | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0513-0](socket/0513-0.json) | Another queue that the server lists | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0516-0](socket/0516-0.json) | Another queue that the server lists | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0518-0](socket/0518-0.json) | Another queue that the server lists | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0521-0](socket/0521-0.json) | New messages of groups | no | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0522-0](socket/0522-0.json) | Who has received and seen messages in groups | 2026-12-27 | not used yet |
| [0590-0](socket/0590-0.json) | Asks the phone for older messages; the answer only says that it was passed on | 2026-12-27 | not used yet |
| [0591-0](socket/0591-0.json) | Tells the phone that a transfer is over | no | not used yet |
| [0592-0](socket/0592-0.json) | Wakes a phone that says it is idle | no | not used yet |
| [0601-0](socket/0601-0.json) | Something was done, such as an upload | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs), [upload.rs](../crates/im-media/src/upload.rs) |
| [0602-0](socket/0602-0.json) | Who is typing | 2026-12-27 | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [0603-1](socket/0603-1.json) | What was done and missed | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0610-1](socket/0610-1.json) | Missed reactions of conversations of two | 2026-12-27 | [reactions.rs](../crates/im-chat/src/reactions.rs) |
| [0611-1](socket/0611-1.json) | Missed reactions of groups | 2026-12-27 | [reactions.rs](../crates/im-chat/src/reactions.rs) |
| [0612-0](socket/0612-0.json) | New reactions | 2026-12-27 | [reactions.rs](../crates/im-chat/src/reactions.rs) |
| [0620-0](socket/0620-0.json) | The file of a message has reached the cloud storage | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0621-0](socket/0621-0.json) | State of the cloud storage | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [3000-0](socket/3000-0.json) | This session was opened somewhere else | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |

<!-- end of index -->
