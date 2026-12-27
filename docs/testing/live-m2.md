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

## Cần người thứ hai

| Việc | Kết quả |
|---|---|
| Nhận ảnh, nhóm ảnh, tệp, nhãn dán, tin thoại, video | |
| Trả lời tin của người khác; điện thoại hiện đúng phần trích dẫn | |
| Người khác thả cảm xúc; ta thấy, và họ thấy cảm xúc của ta | |
| Tất cả những việc trên trong nhóm | |
| Ảnh gửi đi hiện thành một nhóm ảnh trên điện thoại | |
