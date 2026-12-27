# Kiểm tra cột mốc 2 với máy chủ thật

Dùng tài khoản phụ. Chương trình `try_out` (`crates/im-engine/examples/try_out.rs`) tự đi qua các bước ở bảng đầu và chỉ gửi vào
"Tài liệu của tôi".

| Việc | Kết quả |
|---|---|
| Trả lời tin của mình | Đạt, 2026-12-27 |
| Thả và gỡ cảm xúc | Đạt, 2026-12-27 |
| Thu hồi, xóa ở phía mình | Đạt, 2026-12-27 |
| Gửi hai ảnh cùng lúc, tải lại | Đạt, 2026-12-27: 0,1 giây, không cần cookie |
| Gửi tệp 3 MB | Đạt, 2026-12-27: 1,6 giây, địa chỉ đến qua WebSocket |

## Với người thứ hai

Từ 2026-12-27, bằng `look` (`crates/im-engine/examples/look.rs`): kéo tin về một bản sao dữ liệu và chỉ in loại tin.

| Việc | Kết quả |
|---|---|
| Nhận chữ khi ứng dụng đang tắt; tên, ảnh đại diện, số chưa đọc | Đạt |
| Nhận nhóm ba ảnh, nhãn dán | Đạt |
| Nhận và lưu tệp | Đạt sau khi sửa: tệp nằm ở `dlfl.vn`, trước đó bị từ chối |
| Nhận tin thoại | Đạt: đúng thời lượng. Chưa phát được trong ứng dụng |
| Nhận tin trả lời | Đạt sau khi sửa: `globalMsgId` của tin gốc có thể là 0 |
| Người khác thu hồi | Đạt, vẫn giữ nội dung |
| Tin nhóm, tên nhóm, được nhắc tên | Đạt |
| Người khác thả cảm xúc | Chưa có lượt nào trong hàng đợi |
| Trả lời người khác; điện thoại hiện đúng phần trích dẫn | |
| Người khác thấy cảm xúc, "đã xem", "đang nhập" của ta, và ngược lại | |
| Gửi vào nhóm, nhắc tên trong nhóm | |
| Ảnh gửi đi hiện thành một nhóm ảnh trên điện thoại | |
