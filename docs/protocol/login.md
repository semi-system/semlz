# Đăng nhập

## Hồ sơ phiên

| Trường | Giá trị | |
|---|---|---|
| `type` | 23 | máy tính **[một nguồn: zalux-r]** |
| `client_version` | 690 | |
| User-Agent | `ZaloPC-linux-23v690` | |

ctdozlite dùng hồ sơ web (`type` 30, `client_version` 697). Nếu hồ sơ máy tính bị từ chối, đổi
`SessionProfile`, không đổi mã.

`device_id` (trường `imei`) là `{UUID v4}-{MD5 hex của User-Agent}`. **[đối chiếu]** Tạo một lần cho mỗi
tài khoản và giữ mãi; đổi nó thì máy chủ coi là thiết bị mới.

## Xin mã QR

`GET https://wpa.chat.zalo.me/api/login/reqqr`, tag `reqqr`, thân mã hóa:

```json
{"language": "vi", "client_time": 1766700000, "imei": "<device_id>", "computer_name": "PC",
 "logged_uids": "", "self_g": 0, "qr_form": 0}
```

`client_time` tính bằng giây. Kết quả (sau khi bóc): `base64_qr` (PNG), `token_id`, `chk_wait_scan`,
`chk_wait_cfirm`, `qr_timeout` (giây, mặc định 180), `qr_retry`. **[đối chiếu]**

## Chờ quét, rồi chờ xác nhận

`GET chk_wait_scan` rồi `GET chk_wait_cfirm`. Hai địa chỉ do máy chủ trả về; chỉ gọi khi là HTTPS tới tên
miền tin cậy. Phản hồi là JSON không mã hóa.

| Phản hồi | Nghĩa |
|---|---|
| HTTP 408, thân trống hoặc không phải JSON | Chưa có gì. Nghỉ 800 ms rồi hỏi lại **[thật]** |
| `data.display_name`, `data.avatar` | Đã quét, chờ bấm xác nhận trên điện thoại |
| `error_code` -20, hoặc `data.ntk` kèm `chk_wait_scan` mới | Mã đã đổi: hiện mã mới, chuyển sang địa chỉ mới **[một nguồn]** |
| `error_code` 0 kèm cookie `zpw_sek` | Đã xác nhận **[thật]** |
| `error_code` 18012 khi chờ xác nhận, 8, hoặc lỗi không kèm lời | Chưa xác nhận, hỏi tiếp **[một nguồn]** |
| `error_code` khác 0 kèm lời từ chối hoặc hết hạn | Kết thúc: `Expired` |

Máy chủ giữ mỗi lần hỏi khá lâu; đặt thời gian chờ ít nhất 60 giây để không bỏ lỡ lúc quét. **[một nguồn]**

**Khi mã đổi:** ngay sau lần quét đầu, máy chủ có thể trả -20 kèm mã mới, và điện thoại phải quét tiếp mã đó.
**[thật, 2026-12-26, trọn cả luồng]** Phải giữ nguyên phiên này và chỉ đổi ảnh cùng hai địa chỉ chờ. Xin một mã khác
bằng `reqqr` thì lần quét sau lại bị đổi, cứ thế mãi, rồi bị 18012.

Mã mới thường không kèm ảnh (`base64_qr` trống). Tự vẽ mã QR với nội dung `http://zaloapp.com/qr/l?tk={ntk}`.
**[thật, 2026-12-26]**

Mã đã đổi chỉ sống khoảng 11 giây, rồi trả 18010 **[thật, 2026-12-26]**, hoặc 18012 khi chưa ai quét **[một nguồn]**. Khi đó, hoặc khi
thiếu dữ liệu để vẽ, ta xin mã mới, tối đa 5 lần, cách nhau 2 giây.

Cookie đến qua `Set-Cookie` ở bất kỳ bước nào, nên gom từ mọi phản hồi. Cookie có `Max-Age=0`, ngày hết
hạn đã qua, hoặc giá trị `EXPIRED` nghĩa là xóa.

## Đăng nhập bằng số điện thoại và mật khẩu

`POST https://wpa.zaloapp.com/api/login/loginByPasswv2`, tag `loginbypasswv2`. Mọi trường nằm trên query như
khi xin mã QR, thân yêu cầu rỗng. `ref=https://chat.zalo.me` thêm sau khi ký. **[một nguồn: ctdozlite]**

```json
{"phone_num": "0900000001", "iso_country_code": "VN", "password": "<đã mã hóa>", "salt": "<8 ký tự>",
 "cptch_token": "", "cptch_answer": "", "make_answer": 0, "language": "vi", "logged_uids": null,
 "computer_name": "PC", "imei": "<device_id>"}
```

Mã hóa mật khẩu, với `h = HEX_HOA(SHA256("9fc5vEW3-{phone_num}-{device_id}-{salt}"))`:

1. Khóa AES-256 là 32 ký tự ASCII: 16 ký tự đầu ở vị trí chẵn của `h`, rồi 16 ký tự đầu của dãy vị trí lẻ
   sau khi đảo ngược.
2. `password = BASE64(AES256(khóa, salt + mật khẩu viết ngược))`, IV toàn 0.

Mã hóa này chỉ che mật khẩu, vì khóa tính được từ chính các trường gửi kèm. Thứ thật sự bảo vệ là HTTPS.

Thành công khi `error_code` 0 và có cookie `zpw_sek`, hoặc `data.zpw_sek`. Sau đó lấy thông tin phiên từ cùng máy
chủ `wpa.zaloapp.com`. **[chưa rõ]**

| Mã | Nghĩa |
|---|---|
| 18060, 18022 | Sai cách mã hóa hoặc chữ ký. Mật khẩu chưa được xét **[thật]** |
| khác 0 | Bị từ chối. Mã của sai mật khẩu, captcha hay tài khoản bị khóa: **[chưa rõ]** |

Vì chưa biết mã nào đòi captcha, ứng dụng hiện nguyên mã số và mời dùng mã QR, không đoán nguyên nhân.

Số điện thoại gửi ở dạng trong nước, bắt đầu bằng 0. **[chưa rõ]** Chỉ hỗ trợ số Việt Nam.

Mật khẩu không bao giờ được ghi xuống đĩa hay vào nhật ký.

## Lấy thông tin phiên

`GET https://wpa.chat.zalo.me/api/login/getLoginInfo`, tag `getlogininfo`, kèm cookie, thân mã hóa:

```json
{"imei": "<device_id>", "computer_name": "PC", "language": "vi", "ts": 1766700000000}
```

Các trường cần dùng: **[đối chiếu]**

| Trường | Nghĩa |
|---|---|
| `uid` (dự phòng `userId`) | Mã người dùng, chuỗi hoặc số |
| `zpw_enk` | Khóa phiên, base64 |
| `zpw_ws` | Danh sách `wss://` |
| `zpw_service_map_v3` | Tên dịch vụ → danh sách máy chủ |
| `send2me_id` | Hội thoại "Cloud của tôi" |
| `display_name` hoặc `account.display_name` | Tên |

Ngay sau khi xác nhận, máy chủ có thể trả mã 102 trong vài trăm mili giây vì chưa kịp ghi nhận phiên. Thử lại tối đa
ba lần. **[một nguồn: zalux-r]**

Gọi lại điểm cuối này khi khởi động để làm mới danh sách máy chủ. Mã 600 ở đây là hết phiên.

## Máy chủ

Dịch vụ dùng ở cột mốc 1 và máy chủ dự phòng khi danh sách thiếu: **[thật]**

| Tên | Dự phòng |
|---|---|
| `profile` (danh sách bạn bè) | `https://tt-profile-wpa.chat.zalo.me` |
| `conversation` | `https://tt-convers-wpa.chat.zalo.me` |
| `chat` | `https://tt-chat3-wpa.chat.zalo.me` |
| `group` | `https://tt-group-wpa.chat.zalo.me` |

Bỏ qua mọi máy chủ không phải HTTPS (hoặc WSS) hay không thuộc `zalo.me`, `zaloapp.com`, `zdn.vn`,
`zadn.vn`. Thử máy chủ kế tiếp chỉ khi lỗi mạng hoặc HTTP 404; không thử tiếp khi máy chủ đã trả mã lỗi.
