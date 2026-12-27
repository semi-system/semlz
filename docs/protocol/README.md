# Giao thức Zalo mà Semlz dùng

Đây là nguồn duy nhất cho mọi giá trị giao thức trong mã. Mã được viết từ tài liệu này, không từ mã
nguồn của dự án khác. Khi máy chủ xử sự khác tài liệu, sửa tài liệu trước rồi mới sửa mã.

| Tệp | Nội dung |
|---|---|
| [envelope.md](envelope.md) | Mã hóa tham số, chữ ký, phản hồi, mã lỗi |
| [login.md](login.md) | Đăng nhập bằng QR hoặc mật khẩu, thông tin phiên, danh sách máy chủ |
| [realtime.md](realtime.md) | WebSocket: khung, khóa, hàng đợi, nhịp tim |
| [conversations.md](conversations.md) | Bạn bè, nhóm, tin gần nhất, lịch sử nhóm |
| [messages.md](messages.md) | Gửi chữ, trường của tin đến, nhận diện trùng, thu hồi, trả lời, cảm xúc |
| [media.md](media.md) | Các loại tin, ảnh, tệp, nhãn dán |

Hình dạng chính xác của từng yêu cầu, phản hồi và khung, kèm mẫu đã ghi, nằm ở [contract](../../contract/README.md).

Mức tin cậy ghi ở từng mục:

- **[thật]** đã thấy chạy với máy chủ thật, theo ghi chép của dự án tham chiếu
- **[đối chiếu]** hai dự án tham chiếu làm giống nhau
- **[một nguồn]** chỉ một dự án làm vậy
- **[chưa rõ]** phải xác minh bằng phiên thật ở cuối cột mốc 1

Nguồn: tài liệu và mã của ctdozlite (MIT/Apache-2.0) tại commit `a3bb5ea`; hành vi của zalux-r tại
commit `8870c22` chỉ để đối chiếu. Dữ liệu mẫu trong `fixtures/` do chúng tôi tự đặt, mã người dùng
đều là số giả ngắn.

Zalo không công bố và không hỗ trợ giao thức này. Nó có thể đổi bất cứ lúc nào.
