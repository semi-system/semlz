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
| HTTP 408 | Chưa có gì. Nghỉ 800 ms rồi hỏi lại **[thật]** |
| `data.display_name`, `data.avatar` | Đã quét, chờ bấm xác nhận trên điện thoại |
| `error_code` -20, hoặc `data.ntk` kèm `chk_wait_scan` mới | Mã đã đổi: hiện mã mới, chuyển sang địa chỉ mới **[một nguồn]** |
| `error_code` 0 kèm cookie `zpw_sek` | Đã xác nhận **[thật]** |
| `error_code` 18012 khi chờ xác nhận | Chưa xác nhận, hỏi tiếp **[một nguồn]** |
| `error_code` khác 0 kèm lời từ chối hoặc hết hạn | Kết thúc: `Expired` |

Khi mã đổi mà không có ảnh mới (`base64_qr` trống), ảnh phải tự vẽ từ `ntk`. **[chưa rõ]** Ta coi là hết hạn
và mời lấy mã mới.

Cookie đến qua `Set-Cookie` ở bất kỳ bước nào, nên gom từ mọi phản hồi. Cookie có `Max-Age=0`, ngày hết
hạn đã qua, hoặc giá trị `EXPIRED` nghĩa là xóa.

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

Gọi lại điểm cuối này khi khởi động để làm mới danh sách máy chủ. Mã 600 ở đây là hết phiên.

## Máy chủ

Dịch vụ dùng ở cột mốc 1 và máy chủ dự phòng khi danh sách thiếu: **[thật]**

| Tên | Dự phòng |
|---|---|
| `friend` | `https://tt-friend-wpa.chat.zalo.me` |
| `conversation` | `https://tt-convers-wpa.chat.zalo.me` |
| `chat` | `https://tt-chat3-wpa.chat.zalo.me` |
| `group` | `https://tt-group-wpa.chat.zalo.me` |

Bỏ qua mọi máy chủ không phải HTTPS (hoặc WSS) hay không thuộc `zalo.me`, `zaloapp.com`, `zdn.vn`,
`zadn.vn`. Thử máy chủ kế tiếp chỉ khi lỗi mạng hoặc HTTP 404; không thử tiếp khi máy chủ đã trả mã lỗi.
