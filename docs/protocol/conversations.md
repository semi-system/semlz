# Hội thoại

Mọi yêu cầu theo phong bì "sau khi đăng nhập". Mã người dùng và nhóm là số nguyên dài: giữ dạng chuỗi.

## Bạn bè

`GET {profile}/api/social/friend/getfriends` **[đối chiếu]** Dịch vụ là `profile`; gọi ở `friend` thì nhận 404.
**[thật, 2026-12-26]**

```json
{"incInvalid": 1, "page": 1, "count": 20000, "avatar_size": 160, "actiontime": 0, "imei": "<device_id>"}
```

Trả mảng, hoặc đối tượng có `friends`. Mỗi mục: `userId`, `displayName` (tên gợi nhớ), `zaloName`, `avatar`. Tên hiển thị
là `displayName`, trống thì `zaloName`.

## Nhóm

1. `GET {group}/api/group/getlg/v4`, không có `params`. Trả `gridVerMap`: mã nhóm → phiên bản. **[đối chiếu]**
2. `POST {group}/api/group/getmg-v2` với `{"gridVerMap": "{\"2000001\":0}", "imei": "<device_id>"}`. `gridVerMap` là **chuỗi**
   JSON; để mọi phiên bản bằng 0 thì máy chủ luôn trả đủ thông tin. **[đối chiếu]**
3. Trả `gridInfoMap` (mã nhóm → `name`, `avt`, `totalMember`…) và `removedsGroup` (mảng mã nhóm đã rời).

Gửi tối đa 50 nhóm mỗi yêu cầu. Số nhóm tối đa máy chủ nhận mỗi lần: **[chưa rõ]**

## Tin gần nhất

`GET {conversation}/api/preloadconvers/get-last-msgs` với `{"threadIdLocalMsgId": "{}", "imei": "<device_id>"}`; giá trị đầu là chuỗi
JSON. **[thật]** Trả `msgs` và `groupMsgs`, cùng dạng với tin realtime.

Máy vừa đăng nhập nhận danh sách trống, và các hàng đợi cũng trống: lịch sử cũ chỉ có qua đồng bộ từ điện thoại.
Tin gửi từ máy này thì có trong lần gọi sau. **[thật, 2026-12-26]**

Tin trả về không chắc là mới nhất của nhóm đông người **[một nguồn]**, nên chỉ dùng để dựng danh sách ban đầu.

## Lịch sử nhóm

`GET {group}/api/group/history` với `{"grid": "2000001", "count": 50, "imei": "<device_id>"}`. **[đối chiếu]** Trả `groupMsgs`. Không có
điểm cuối tương đương cho hội thoại riêng: lịch sử cũ chỉ có trên điện thoại.

## Thành viên nhóm

1. `getmg-v2` cho nhóm đó trả `gridInfoMap[mã].memVerList`: mảng `"<mã người>_<phiên bản>"`. **[đối chiếu]**
2. `POST {profile}/api/social/group/members` với `{"friend_pversion_map": ["<mã người>_0", …]}`, tối đa 50 người mỗi lần, trả
   `profiles`: mã người → `displayName, zaloName, avatar`. **[một nguồn: zalux-r]**
