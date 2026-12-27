# Tin nhắn

## Gửi chữ

| | Riêng | Nhóm |
|---|---|---|
| Điểm cuối | `POST {chat}/api/message/sms` | `POST {group}/api/group/sendmsg` |
| Thân | `toid, message, clientId, imei, ttl: 0` | `grid, message, clientId, imei, visibility: 0` |

**[thật với tin riêng, 2026-12-26]** `clientId` là số, mili giây hiện tại, phải luôn tăng trong một tài khoản. Phản hồi có `msgId`, chuỗi
hoặc số. Độ dài tối đa của một tin: **[chưa rõ]**, nhiều nguồn nói khoảng 2.000 ký tự; máy chủ từ chối thì báo lỗi, không
tự cắt.

## Tin đến

| Trường | Nghĩa |
|---|---|
| `msgId` | Mã máy chủ |
| `cliMsgId` | Mã phía người gửi; với tin của ta chính là `clientId` |
| `uidFrom` | Người gửi. `"0"` hoặc mã của ta là tin gửi đi |
| `idTo` | Tin riêng gửi đi: người nhận. Tin nhóm: mã nhóm |
| `dName` | Tên người gửi |
| `ts` | Thời gian, mili giây, chuỗi hoặc số |
| `msgType` | `webchat` là chữ thường |
| `content` | Chuỗi với `webchat`; đối tượng với loại khác |

Hội thoại của tin: nhóm → `idTo`; riêng gửi đi → `idTo`; riêng nhận → `uidFrom`. Mọi mã có thể là số hoặc chuỗi. **[đối chiếu]**

`webchat` mà `content` là đối tượng (tin có trích dẫn hoặc nhắc tên) thì chữ nằm ở `content.title`. **[một nguồn]**

Tin thuộc loại khác `webchat` lưu nguyên văn và hiện dòng thay thế. Tin có `isE2EE` khác 0 cũng vậy, với dòng
riêng cho tin mã hóa đầu cuối.

## Nhận diện trùng

Cùng một tin đến nhiều lần: đẩy trực tiếp, kéo hàng đợi, tin gần nhất, lịch sử nhóm, và bản sao của tin ta gửi.

1. Cùng hội thoại và cùng `msgId` là một tin.
2. Tin gửi đi có `cliMsgId` trùng `clientId` của dòng đang chờ thì gộp vào dòng đó và nhận `msgId`.
3. `msgId` trống hoặc `"0"` không nhận diện được gì; bỏ qua tin không có mã nào.
4. Không bao giờ gộp theo nội dung hay thời gian.
5. Hai `msgId` khác nhau không bao giờ là một tin, kể cả khi trùng `cliMsgId`.

## Thu hồi

Đến như một tin riêng, qua cùng các đường với tin thường: `msgType` là `chat.undo`, `content` là đối tượng hoặc
chuỗi JSON trỏ tới tin gốc. **[đối chiếu]**

| Trường trong `content` | Nghĩa |
|---|---|
| `globalMsgId` (cũng gặp `msgId`, `realMsgId`, `undoMsgId`, `srcMsgId`) | `msgId` của tin gốc |
| `cliMsgId` (cũng gặp `clientId`) | `cliMsgId` của tin gốc |

Tên trường nào thật sự được dùng: **[chưa rõ]**, nên đọc theo thứ tự trên và bỏ qua giá trị 0.

Semlz đánh dấu tin gốc và giữ nội dung đã nhận, chỉ trên máy này. Tin thu hồi trước khi tới máy thì không có nội
dung để giữ. Sự kiện thu hồi không tính là tin chưa đọc.

`chat.delete` là tin tự xóa ở phía mình trên thiết bị khác. Hiện chỉ bỏ qua sự kiện này, không xóa theo.

**Tự thu hồi:** `POST {chat}/api/message/undo` với `toid, msgId, clientId, cliMsgIdUndo`; nhóm
`{group}/api/group/undomsg` thêm `grid, visibility: 0, imei`. `cliMsgIdUndo` là `cliMsgId` của tin gốc. **[thật với tin riêng, 2026-12-27]** Giới hạn thời
gian cho phép: **[chưa rõ]**, máy chủ từ chối thì báo lỗi.

## Xóa ở phía mình

`POST {chat}/api/message/delete` với `cliMsgId (mới), msgs: [{cliMsgId, globalMsgId, ownerId, destId}], onlyMe: 1, toid, imei`; nhóm
`{group}/api/group/deletemsg` dùng `grid`, không có `imei`. **[thật với tin riêng, 2026-12-27]**

Khi xóa trên thiết bị khác, tin `chat.delete` mang mảng `content: [{globalDelMsgId, clientDelMsgId, uidFrom, uidTo}]`. Semlz bỏ
qua: tin đã có trên máy này chỉ bị xóa khi người dùng xóa tại đây.

## Trả lời

`POST {chat}/api/message/quote` hoặc `{group}/api/group/quote`. **[thật với tin riêng, 2026-12-27; nhóm theo ghi chép của ctdozlite]**

Như tin chữ, thêm `qmsgOwner` (mã người viết tin gốc), `qmsgId`, `qmsgCliId`, `qmsgType` (số ở [media.md](media.md)), `qmsgTs`, `qmsg`
(chữ của tin gốc), và `qmsgAttach` (chuỗi JSON của `content`) khi tin gốc là ảnh hay tệp. Nhóm thêm `language: "vi"`.

`qmsgOwner` hoặc `qmsgCliId` sai thì máy chủ vẫn nhận, nhưng điện thoại hiện thành tin thường. Vì vậy chỉ cho trả
lời tin có đủ hai mã.

Tin đến mang trường `quote`, là đối tượng hoặc chuỗi JSON: `globalMsgId, cliMsgId, ownerId, fromD` (tên), `msg`, `ts, attach`.
`globalMsgId` có thể là `0`; khi đó chỉ còn `cliMsgId`. **[thật, 2026-12-27]**

## Nhắc tên trong nhóm

`POST {group}/api/group/mention`, như tin chữ, thêm `mentionInfo`: chuỗi JSON của mảng `{pos, uid, len, type}`. Vị trí và độ dài
tính bằng đơn vị UTF-16, gồm cả dấu `@`. `uid: "-1", type: 1` là nhắc tất cả; còn lại `type: 0`. Khi trả lời thì cùng
trường đó đi với `quote`. **[đối chiếu]** Tin đến mang mảng `mentions` cùng dạng.

## Cảm xúc

`POST {reaction}/api/message/reaction` với `{"react_list": [{"message": "<chuỗi JSON>", "clientId": ms}], "toid"}`; nhóm
`/api/group/reaction` với `grid, imei`. Dịch vụ `reaction`, dự phòng `https://reaction.chat.zalo.me`. **[thật với tin riêng, 2026-12-27]**

Chuỗi JSON: `{"rMsg": [{"gMsgID": <msgId>, "cMsgID": <cliMsgId>, "msgType": 1}], "rIcon", "rType", "source": 6}`. Hai mã là số.

| | `rIcon` | `rType` |
|---|---|---|
| ❤️ | `/-heart` | 5 |
| 👍 | `/-strong` | 3 |
| 😆 | `:>` | 0 |
| 😮 | `:o` | 32 |
| 😭 | `:-(( `, có dấu cách cuối | 2 |
| 😡 | `:-h` | 20 |
| Gỡ | trống | -1 |

Nhận qua WebSocket ở mảng `reacts` và `reactGroups` (cmd 612 khi đang diễn ra, 610 và 611 khi kéo hàng đợi). Mỗi mục có
`uidFrom, idTo, dName, ts, msgId` và `content` cùng dạng trên; `msgId` là mã của lượt thả, không phải của tin. `rIcon` trống mà
`rType` từ 0 trở lên thì tra ngược theo bảng. Lần kéo đầu của 610 và 611 dùng `lastId: null`. **[một nguồn]**

Semlz lưu mỗi người một lần cho mỗi biểu tượng, nên xử lý lại cùng một lượt không làm tăng số đếm.

## Đã xem và đang nhập

- Báo đã xem: `POST {chat}/api/message/seenv2` hoặc `{group}/api/group/seenv2` với `msgInfos` (chuỗi JSON) và `imei`. `msgInfos` là
  `{"data": [{cmi, gmi, si, di, mt, st: 0, at: 0, cmd: 0, ts}], "senderId" | "grid"}`: mã phía gửi, mã máy chủ, người gửi, nhóm hoặc
  `"0"`, `msgType`, thời gian. **[đối chiếu]**
- Báo đang nhập: `…/api/message/typing` hoặc `…/api/group/typing` với `toid, destType: 3, imei` hoặc `grid, imei`. Tối đa 4 giây một
  lần. **[đối chiếu]**
- Người khác đã nhận, đã xem: cmd 502, mảng `delivereds`, `seens`. Mỗi mục là đối tượng hoặc chuỗi JSON. Mục trong `delivereds` là
  `{msgId, realMsgId, deliveredUids[], seenUids[], seen, mSTs}`, người nhận là phần tử của `deliveredUids`; đã xem khi `seen` khác 0
  hoặc có trong `seenUids`. Mục trong `seens` là `{idTo, msgId, realMsgId}`, `idTo` là người đã xem. **[thật với `delivereds`, 2026-12-27; `seens` một nguồn: zca-js]**. `realMsgId` có thể là "0".
  Có nguồn khác ghi người ở `uidFrom` và mốc ở `ts`, và sub 2 nghĩa là đã xem dù nằm trong `delivereds`; Semlz đọc cả hai cách.
  Mốc là `realMsgId`, không có thì `msgId`.
- Với nhóm: cmd 522, mảng `delivereds` và `groupSeens`, mỗi mục có thêm `groupId`. Semlz chưa hiện, nên bỏ qua.
- Người khác đang nhập: `data.actions[]` với `act_type: "typing"`, `data` là chuỗi
  `"uid":"…", "ts": "…", "isPC":0`, tức JSON thiếu dấu ngoặc nhọn **[thật, 2026-12-27]**, và có thêm `gid` khi là nhóm
  **[chưa rõ với nhóm]**.
