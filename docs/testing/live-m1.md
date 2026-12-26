# Thử với Zalo thật: cột mốc 1

Dùng **tài khoản phụ**. Zalo có thể hạn chế tài khoản dùng ứng dụng bên thứ ba, và Zalo PC của tài khoản đó sẽ
bị đăng xuất. Bước chưa có kết quả thì mới chỉ chạy với máy chủ giả.

Mở `build/windows/Semlz/Semlz.exe`. Dữ liệu nằm ở `%LOCALAPPDATA%\semlz`.

| # | Làm | Phải thấy | Kết quả |
|---|---|---|---|
| 1 | Mở ứng dụng | Mã QR hiện trong vài giây | Đạt 26/12 |
| 2 | Quét bằng Zalo trên điện thoại. Nếu Semlz báo mã vừa đổi thì quét tiếp mã mới | Hiện tên bạn, mời xác nhận | Đạt 26/12, phải quét hai lần |
| 3 | Xác nhận trên điện thoại | Vào màn hình tin nhắn, danh sách hội thoại hiện dần. Máy mới có thể chưa có tin nào | Đạt 26/12 |
| 4 | Nhờ người khác nhắn cho bạn | Tin hiện ngay, có số tin chưa đọc | |
| 5 | Gửi tin cho một người | "Đang gửi…" rồi "✓ Đã gửi", điện thoại cũng có, không bị hai lần | Đạt 26/12 với "Tài liệu của tôi"; chưa thử với người khác |
| 6 | Nhận và gửi trong một nhóm | Đúng tên người gửi | |
| 7 | Gửi từ điện thoại | Tin hiện trên máy | |
| 8 | Tắt mạng, gửi một tin, bật lại | Có dải báo mất kết nối; tin báo chưa gửi được; tự nối lại | |
| 9 | Cho máy ngủ vài phút rồi mở | Nối lại trong vài giây, tin trong lúc ngủ đều có | |
| 10 | Đóng rồi mở lại ứng dụng | Không cần quét lại, tin cũ hiện ngay | Đạt 26/12 |
| 11 | Gõ nhanh tiếng Việt vài câu, sửa giữa câu | Không mất chữ, Enter gửi đúng cả câu | |
| 12 | Để ứng dụng tắt một buổi trong một nhóm đông tin | Không thiếu tin nào so với điện thoại | |
| 13 | Nhờ người khác gửi một tin rồi thu hồi | Tin đổi thành "Tin nhắn đã được thu hồi", bấm "Xem lại" thấy nội dung | |
| 14 | Mở Zalo PC cùng tài khoản trong lúc Semlz đang chạy | Ghi lại bên nào bị đăng xuất, và hai bên có thay nhau đẩy nhau ra không | |
| 15 | Đăng xuất, đăng nhập lại bằng số điện thoại và mật khẩu | Vào được, hoặc báo mã số. **Ghi lại mã số** | |

Bước 15 làm sau cùng: thử sai nhiều lần có thể khiến Zalo tạm khóa đăng nhập.

## Khi có bước hỏng

Gửi lại số bước, điều đã thấy, và tệp `%LOCALAPPDATA%\semlz\log.txt`. Tệp này chỉ ghi địa chỉ máy chủ, mã trạng
thái và thời điểm. Nó không chứa tin nhắn, tên, số điện thoại, mật khẩu hay khóa; có kiểm thử tự động cho việc
đó. Đừng gửi các tệp khác trong thư mục.
