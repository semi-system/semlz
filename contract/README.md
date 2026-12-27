# Hợp đồng giao tiếp với máy chủ

Mỗi yêu cầu HTTP và mỗi loại khung WebSocket có một tệp mẫu ở đây: gửi gì, nhận về gì, mã lỗi, điều cần lưu ý. Khi làm chức năng
mới hay sửa lỗi, đọc mẫu ở đây trước; không cần đọc lại nhật ký hay phân tích lại phản hồi.

- `http/<dịch vụ>/<đường dẫn>.json`: tên dịch vụ là tên trong `zpw_service_map_v3`.
- `socket/<cmd>-<sub>.json`: `sent` là khung ta gửi, `received` là khung nhận về.
- `pages/`: trang mà dịch vụ tự vẽ cho một số tin, như tài khoản ngân hàng; đã rút gọn, mọi giá trị là bịa.
- [docs/protocol](../docs/protocol/README.md) giải thích cách mã hóa, đăng nhập và ý nghĩa; ở đây là hình dạng chính xác.

## Đọc một tệp mẫu

| Phần | Nghĩa |
|---|---|
| `what` | Dùng để làm gì |
| `seen` | Ngày ghi được phản hồi thật; `null` là chưa, khi đó `notes` nói mẫu lấy từ đâu |
| `request.params`, `sent.body` | Trước khi mã hóa |
| `response`, `received` | Sau khi giải mã. `response` là phần `data` bên trong mọi lớp vỏ |
| `errors` | Mã lỗi → nghĩa |

Mọi giá trị có thể cho biết ai hay cái gì đều đã bị thay trước khi ghi ra đĩa:

| Trong mẫu | Bản gốc |
|---|---|
| `<chuỗi 12>` | Chữ dài 12 ký tự |
| `1000000000000000012` | Mã hoặc số lớn, giữ nguyên số chữ số. Cùng một số trong một lần ghi là cùng một thứ |
| `1700000000123`, `1700000123` | Thời điểm, mili giây hoặc giây |
| `https://x.zdn.vn/x.jpg` | Địa chỉ, chỉ giữ tên miền chính và đuôi |

Số từ 999 trở xuống và tên trường được giữ. Danh sách chỉ giữ một mục cho mỗi loại, gộp mọi trường đã thấy, nên một mục có thể có nhiều
trường hơn một phản hồi thật.

## Ghi thêm hoặc ghi lại

Trên một bản sao của thư mục dữ liệu, khi ứng dụng đang tắt:

```bash
cargo build --release -p im-engine --features record --examples
SEMLZ_RECORD=ghi look DATA semlz 15             # hàng đợi, danh sách; chỉ đọc
SEMLZ_RECORD=ghi try_out DATA semlz "chữ" TỆP…  # gửi vào "Tài liệu của tôi"
SEMLZ_RECORD=ghi ask DATA semlz câu-hỏi.json    # endpoint bất kỳ chưa có trong mã
python3 tools/contract.py take ghi              # gộp vào đây
python3 tools/contract.py index                 # viết lại mục lục
```

Sau đó điền `what` cho tệp mới. `tools/contract.py check` chạy trong `tools/check.sh` và CI: báo lỗi khi mã gọi một đường dẫn chưa
có mẫu, mẫu có dữ liệu trông như thật, hoặc mục lục cũ. `crates/im-chat/tests/contract.rs` đọc chính các mẫu này bằng mã của Semlz.

## Mục lục

<!-- bắt đầu mục lục -->

### HTTP, dịch vụ `ai_features`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [POST /api/aifeatures/voice2text](http/ai_features/aifeatures.voice2text.json) | Chuyển một tin thoại thành chữ | 2026-12-27 | [voice.rs](../crates/im-chat/src/voice.rs) |

### HTTP, dịch vụ `auth`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [GET /api/login/getLoginInfo](http/auth/login.getLoginInfo.json) | Khóa phiên, danh sách máy chủ, cấu hình | 2026-12-27 | [info.rs](../crates/im-auth/src/info.rs) |
| [POST /api/login/loginByPasswv2](http/auth/login.loginByPasswv2.json) | Đăng nhập bằng số điện thoại và mật khẩu | chưa | [password.rs](../crates/im-auth/src/password.rs) |
| [GET /api/login/reqqr](http/auth/login.reqqr.json) | Xin mã QR để đăng nhập | chưa | [qr.rs](../crates/im-auth/src/qr.rs) |
| [GET /api/setting/me](http/auth/setting.me.json) | Cài đặt của tài khoản, chung cho mọi thiết bị | 2026-12-27 | [settings.rs](../crates/im-auth/src/settings.rs) |
| [GET /api/setting/update](http/auth/setting.update.json) | Đổi cài đặt của tài khoản | 2026-12-27 | [settings.rs](../crates/im-auth/src/settings.rs) |

### HTTP, dịch vụ `chat`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [POST /api/message/delete](http/chat/message.delete.json) | Xóa tin ở phía mình | 2026-12-27 | [remove.rs](../crates/im-chat/src/remove.rs) |
| [POST /api/message/quote](http/chat/message.quote.json) | Trả lời một tin | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/seenv2](http/chat/message.seenv2.json) | Báo đã xem | chưa | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [POST /api/message/sms](http/chat/message.sms.json) | Gửi chữ cho một người | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/sticker](http/chat/message.sticker.json) | Gửi nhãn dán cho một người | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/typing](http/chat/message.typing.json) | Báo đang nhập | chưa | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [POST /api/message/undo](http/chat/message.undo.json) | Thu hồi tin của mình với mọi người | 2026-12-27 | [remove.rs](../crates/im-chat/src/remove.rs) |

### HTTP, dịch vụ `conversation`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [GET /api/conv/autodelete/getConvers](http/conversation/conv.autodelete.getConvers.json) | Các hội thoại có tin tự xóa | 2026-12-27 | chưa dùng |
| [GET /api/conv/getUnreadMark](http/conversation/conv.getUnreadMark.json) | Các hội thoại được đánh dấu chưa đọc bằng tay | 2026-12-27 | chưa dùng |
| [GET /api/hiddenconvers/get-all](http/conversation/hiddenconvers.get-all.json) | Các hội thoại bị ẩn và mã PIN | 2026-12-27 | chưa dùng |
| [GET /api/pinconvers/list](http/conversation/pinconvers.list.json) | Các hội thoại đã ghim | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/pinconvers/updatev2](http/conversation/pinconvers.updatev2.json) | Ghim, bỏ ghim hội thoại | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [GET /api/preloadconvers/get-last-msgs](http/conversation/preloadconvers.get-last-msgs.json) | Tin gần nhất của mọi hội thoại | 2026-12-27 | [history.rs](../crates/im-chat/src/history.rs) |

### HTTP, dịch vụ `file`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [POST /api/group/asyncfile/msg](http/file/group.asyncfile.msg.json) | Gửi tệp đã tải lên vào nhóm | chưa | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/asyncfile/upload](http/file/group.asyncfile.upload.json) | Tải một tệp cho nhóm | chưa | [upload.rs](../crates/im-media/src/upload.rs) |
| [POST /api/group/photo_original/send](http/file/group.photo_original.send.json) | Gửi ảnh đã tải lên vào nhóm | chưa | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/asyncfile/msg](http/file/message.asyncfile.msg.json) | Gửi tệp đã tải lên | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/asyncfile/upload](http/file/message.asyncfile.upload.json) | Tải một tệp lên, từng mảnh | 2026-12-27 | [upload.rs](../crates/im-media/src/upload.rs) |
| [POST /api/message/photo_original/send](http/file/message.photo_original.send.json) | Gửi ảnh đã tải lên | 2026-12-27 | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/message/photo_original/upload](http/file/message.photo_original.upload.json) | Tải một ảnh lên, từng mảnh | 2026-12-27 | [upload.rs](../crates/im-media/src/upload.rs) |

### HTTP, dịch vụ `friend`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [GET /api/friend/recommendsv2/list](http/friend/friend.recommendsv2.list.json) | Gợi ý kết bạn | 2026-12-27 | chưa dùng |
| [GET /api/friend/requested/list](http/friend/friend.requested.list.json) | Lời mời kết bạn | 2026-12-27 | chưa dùng |

### HTTP, dịch vụ `group`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [POST /api/group/deletemsg](http/group/group.deletemsg.json) | Xóa tin trong nhóm ở phía mình | chưa | [remove.rs](../crates/im-chat/src/remove.rs) |
| [GET /api/group/getlg/v4](http/group/group.getlg.v4.json) | Mã và phiên bản của các nhóm đang tham gia | 2026-12-27 | [lib.rs](../crates/im-contacts/src/lib.rs) |
| [POST /api/group/getmg-v2](http/group/group.getmg-v2.json) | Thông tin của các nhóm | 2026-12-27 | [lib.rs](../crates/im-contacts/src/lib.rs) |
| [GET /api/group/history](http/group/group.history.json) | Tin cũ của nhóm | chưa | [history.rs](../crates/im-chat/src/history.rs) |
| [POST /api/group/mention](http/group/group.mention.json) | Gửi chữ có nhắc tên vào nhóm | chưa | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/quote](http/group/group.quote.json) | Trả lời một tin trong nhóm | chưa | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/seenv2](http/group/group.seenv2.json) | Báo đã xem trong nhóm | chưa | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [POST /api/group/sendmsg](http/group/group.sendmsg.json) | Gửi chữ vào nhóm | chưa | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/sticker](http/group/group.sticker.json) | Gửi nhãn dán vào nhóm | chưa | [send.rs](../crates/im-chat/src/send.rs) |
| [POST /api/group/typing](http/group/group.typing.json) | Báo đang nhập trong nhóm | chưa | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [POST /api/group/undomsg](http/group/group.undomsg.json) | Thu hồi tin của mình trong nhóm | chưa | [remove.rs](../crates/im-chat/src/remove.rs) |

### HTTP, dịch vụ `group_board`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [GET /api/board/listReminder](http/group_board/board.listReminder.json) | Lời nhắc trong nhóm | chưa | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [POST /api/board/oneone/create](http/group_board/board.oneone.create.json) | Tạo lời nhắc cho hai người | 2026-12-27 | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [GET /api/board/oneone/list](http/group_board/board.oneone.list.json) | Lời nhắc trong cuộc trò chuyện hai người | 2026-12-27 | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [POST /api/board/oneone/remove](http/group_board/board.oneone.remove.json) | Xóa lời nhắc của hai người | 2026-12-27 | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [POST /api/board/topic/createv2](http/group_board/board.topic.createv2.json) | Tạo lời nhắc trong nhóm | chưa | [reminders.rs](../crates/im-chat/src/reminders.rs) |
| [POST /api/board/topic/remove](http/group_board/board.topic.remove.json) | Xóa lời nhắc trong nhóm | chưa | [reminders.rs](../crates/im-chat/src/reminders.rs) |

### HTTP, dịch vụ `label`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [GET /api/archivedchat/list](http/label/archivedchat.list.json) | Các hội thoại đã lưu trữ | 2026-12-27 | chưa dùng |
| [GET /api/convlabel/get](http/label/convlabel.get.json) | Thẻ phân loại và hội thoại của từng thẻ | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/convlabel/update](http/label/convlabel.update.json) | Lưu lại mọi thẻ phân loại | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |

### HTTP, dịch vụ `profile`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [GET /api/social/friend/getfriends](http/profile/social.friend.getfriends.json) | Danh sách bạn bè | 2026-12-27 | [lib.rs](../crates/im-contacts/src/lib.rs) |
| [POST /api/social/friend/getprofiles/v2](http/profile/social.friend.getprofiles.v2.json) | Hồ sơ của vài người | 2026-12-27 | chưa dùng |
| [POST /api/social/group/members](http/profile/social.group.members.json) | Tên và ảnh của thành viên nhóm | chưa | [lib.rs](../crates/im-contacts/src/lib.rs) |
| [GET /api/social/profile/getmute](http/profile/social.profile.getmute.json) | Các hội thoại đang tắt thông báo | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |
| [POST /api/social/profile/setmute](http/profile/social.profile.setmute.json) | Tắt, bật thông báo của một hội thoại | 2026-12-27 | [arrangement.rs](../crates/im-contacts/src/arrangement.rs) |

### HTTP, dịch vụ `reaction`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [POST /api/group/reaction](http/reaction/group.reaction.json) | Thả, gỡ cảm xúc trong nhóm | chưa | [reactions.rs](../crates/im-chat/src/reactions.rs) |
| [POST /api/message/reaction](http/reaction/message.reaction.json) | Thả, gỡ cảm xúc | 2026-12-27 | [reactions.rs](../crates/im-chat/src/reactions.rs) |

### HTTP, dịch vụ `sticker`

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [GET /api/message/sticker/category/list/v2](http/sticker/message.sticker.category.list.v2.json) | Các bộ nhãn dán | 2026-12-27 | [stickers.rs](../crates/im-chat/src/stickers.rs) |
| [GET /api/message/sticker/category/sticker_detail](http/sticker/message.sticker.category.sticker_detail.json) | Thông tin của vài nhãn dán | 2026-12-27 | [stickers.rs](../crates/im-chat/src/stickers.rs) |
| [GET /api/message/sticker/personalized/list](http/sticker/message.sticker.personalized.list.json) | Các bộ nhãn dán của tài khoản | 2026-12-27 | [stickers.rs](../crates/im-chat/src/stickers.rs) |
| [GET /api/message/sticker/search](http/sticker/message.sticker.search.json) | Tìm nhãn dán theo chữ | 2026-12-27 | [stickers.rs](../crates/im-chat/src/stickers.rs) |

### Khung WebSocket

| Mẫu | Việc | Đã thấy thật | Mã |
|---|---|---|---|
| [0001-1](socket/0001-1.json) | Khung đầu tiên: khóa của kết nối và các hàng đợi | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0002-1](socket/0002-1.json) | Nhịp tim, ta gửi | chưa | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0501-0](socket/0501-0.json) | Tin mới, trò chuyện hai người | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0502-0](socket/0502-0.json) | Người kia đã nhận, đã xem | 2026-12-27 | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [0510-1](socket/0510-1.json) | Tin đã lỡ, trò chuyện hai người | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0511-1](socket/0511-1.json) | Tin đã lỡ trong nhóm | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0513-0](socket/0513-0.json) | Hàng đợi khác mà máy chủ liệt kê | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0516-0](socket/0516-0.json) | Hàng đợi khác mà máy chủ liệt kê | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0518-0](socket/0518-0.json) | Hàng đợi khác mà máy chủ liệt kê | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0521-0](socket/0521-0.json) | Tin mới trong nhóm | chưa | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0601-0](socket/0601-0.json) | Báo việc xong: ảnh, tệp đã sẵn sàng | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs), [upload.rs](../crates/im-media/src/upload.rs) |
| [0602-0](socket/0602-0.json) | Ai đang nhập | 2026-12-27 | [receipts.rs](../crates/im-chat/src/receipts.rs) |
| [0603-1](socket/0603-1.json) | Những báo việc xong đã lỡ | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0610-1](socket/0610-1.json) | Cảm xúc đã lỡ, trò chuyện hai người | 2026-12-27 | [reactions.rs](../crates/im-chat/src/reactions.rs) |
| [0611-1](socket/0611-1.json) | Cảm xúc đã lỡ trong nhóm | 2026-12-27 | [reactions.rs](../crates/im-chat/src/reactions.rs) |
| [0612-0](socket/0612-0.json) | Cảm xúc mới | 2026-12-27 | [reactions.rs](../crates/im-chat/src/reactions.rs) |
| [0620-0](socket/0620-0.json) | Tệp của tin vừa gửi đã vào kho lưu trữ đám mây | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [0621-0](socket/0621-0.json) | Trạng thái kho lưu trữ đám mây | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |
| [3000-0](socket/3000-0.json) | Phiên này đang được mở ở một nơi khác | 2026-12-27 | [realtime.rs](../crates/im-chat/src/realtime.rs) |

<!-- hết mục lục -->
