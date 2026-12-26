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
