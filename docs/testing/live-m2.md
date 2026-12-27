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
| Ghim, tắt thông báo, gắn nhãn, rồi trả lại như cũ | Đạt, 2026-12-27: 16 đến 46 ms |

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
| Vị trí, danh thiếp, nhắc hẹn, thẻ ngân hàng | Nhận và hiện đủ. Mã VietQR do Semlz tự vẽ, ứng dụng ngân hàng quét ra đúng ngân hàng |
| Tin nhóm, tên nhóm, được nhắc tên | Đạt |
| Người khác thả cảm xúc | Đạt: trái tim hiện sau khoảng 5 giây |
| Gửi chữ, trả lời, ảnh kèm lời cho người khác | Đạt: điện thoại hiện đúng cả ba và phần trích dẫn |
| Thấy người khác đã nhận, đã xem, đang nhập | Đạt sau khi sửa: "đã nhận" sau 0,3 đến 0,7 giây. Hai bên đều phải bật trạng thái đã xem |
| Người khác thấy cảm xúc, "đã xem", "đang nhập" của ta | |
| Mở thẳng một cuộc trò chuyện ngay khi khởi động | Đạt sau khi sửa: trước đó báo chưa có tin nhắn nào |
| Gửi vào nhóm, nhắc tên trong nhóm | |
| Ảnh gửi đi hiện thành một nhóm ảnh trên điện thoại | |
