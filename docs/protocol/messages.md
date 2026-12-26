# Tin nhắn

## Gửi chữ

| | Riêng | Nhóm |
|---|---|---|
| Điểm cuối | `POST {chat}/api/message/sms` | `POST {group}/api/group/sendmsg` |
| Thân | `toid, message, clientId, imei, ttl: 0` | `grid, message, clientId, imei, visibility: 0` |

**[đối chiếu]** `clientId` là số, mili giây hiện tại, phải luôn tăng trong một tài khoản. Phản hồi có `msgId`, chuỗi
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
