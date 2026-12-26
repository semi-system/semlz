# Phong bì yêu cầu và phản hồi

## Trước khi đăng nhập

Dùng cho `reqqr`, `getLoginInfo`, `getServerInfo`. **[thật]**

Ký hiệu: AES-CBC luôn dùng IV 16 byte 0 và đệm PKCS7.

1. Khóa tĩnh `K` là 32 ký tự ASCII `3FC4F0D2AB50057BCE0D90D9187A22B1`, dùng thẳng làm khóa AES-256.
2. `zcid = HEX_HOA(AES256(K, "{type},{device_id},{first_launch_ms}"))`.
3. `zcid_ext` là chuỗi hex thường ngẫu nhiên, 6–12 ký tự, tạo mới cho mỗi yêu cầu.
4. Khóa yêu cầu gồm 32 ký tự ASCII, với `h = HEX_HOA(MD5(zcid_ext))`:
   - 8 ký tự đầu trong các vị trí chẵn (0, 2, 4…) của `h`
   - 12 ký tự đầu trong các vị trí chẵn của `zcid`
   - 12 ký tự đầu của dãy vị trí lẻ của `zcid` sau khi đảo ngược
5. `params = BASE64(AES256(khóa yêu cầu, JSON thân))`.
6. Các trường được ký: `zcid, zcid_ext, enc_ver="v2", params, type, client_version`.
7. `signkey = hex_thường(MD5("zsecure" + tag + các giá trị nối theo thứ tự tên trường tăng dần))`.
   `tag` là tên điểm cuối viết thường, bỏ dấu gạch.
8. Gửi tất cả trên query, và **không gửi thêm trường nào khác**: máy chủ tính lại chữ ký trên mọi trường nhận được,
   trường thừa bị trả 18022. **[thật, 2026-12-26: `nretry=0` khi xin mã QR]** Ngoại lệ đã biết là `ref` khi đăng nhập bằng
   mật khẩu.

Phản hồi có `data` là chuỗi base64, mở bằng cùng khóa yêu cầu.

`getServerInfo` không mã hóa thân; nó ký thẳng `imei, type, client_version, computer_name`.

## Sau khi đăng nhập

- Mọi URL có `zpw_ver={api_version}&zpw_type={api_type}`. **[đối chiếu]**
- `params = BASE64(AES(khóa phiên, JSON thân))`, khóa phiên là `zpw_enk` giải base64, dài 16 byte
  (AES-128) hoặc 32 byte (AES-256). **[đối chiếu]**
- GET đặt `params` trên query. POST gửi `application/x-www-form-urlencoded` với trường `params`.
- Tiêu đề bắt buộc: `Origin: https://chat.zalo.me`, `Referer: https://chat.zalo.me/`, cookie phiên. **[thật]**

## Đọc phản hồi

Dạng ngoài: `{"error_code": 0, "error_message": "...", "data": ...}`. **[thật]**

1. `error_code` khác 0 là lỗi, kể cả khi HTTP 200.
2. `data` là chuỗi: thử mở bằng khóa của yêu cầu; kết quả là JSON.
3. Kết quả đó có thể lại là một phong bì `{error_code, data}`. Bóc tiếp và kiểm tra `error_code` của
   lớp trong. Chữ ký sai chẳng hạn chỉ hiện ở lớp trong.
4. `data` của lớp trong có thể là chuỗi JSON chưa phân tích.
5. Thân phản hồi có thể nén gzip mà không khai báo tiêu đề; nhận ra bằng hai byte `1f 8b`. **[một nguồn]**

Không mở được thì là lỗi giao thức, không phải hết phiên.

## Mã lỗi

| Mã | Nghĩa | Ta xử lý |
|---|---|---|
| 0 | Thành công | |
| 600, -102 | Phiên không còn hiệu lực **[thật]** | `SessionExpired` |
| 18012 | Xin mã QR quá nhiều, kèm `data.time_left` (ms) **[thật]** | `RateLimited` |
| 18022 | Chữ ký sai **[thật]** | `Rejected`, ghi nhật ký |
| 18060 | Sai cách mã hóa **[thật]** | `Rejected`, ghi nhật ký |
| HTTP 429 | Quá nhiều yêu cầu | `RateLimited` |
| Khác | | `Rejected` |
