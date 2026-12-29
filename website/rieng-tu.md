---
title: "Semlz làm gì với dữ liệu của bạn"
description: "Semlz không có máy chủ riêng và không thu thập gì. Ứng dụng kết nối tới đâu, giữ gì trên máy bạn, và người khác biết gì về bạn."
permalink: /rieng-tu/
other: /en/privacy/
date: 2026-12-29T21:00:00+07:00
last_modified_at: 2026-12-29
---

[← Semlz](index.md)

**Semlz không có máy chủ riêng, không thu thập, không đếm và không quảng cáo.** Người làm ra Semlz không xem được gì của bạn. Đây là bản tóm tắt; bản đầy
đủ bằng tiếng Anh là [PRIVACY.md](https://github.com/semi-system/semlz/blob/main/PRIVACY.md).

Semlz là ứng dụng **không chính thức**. Tin nhắn vẫn đi qua máy chủ của Zalo, theo điều khoản của Zalo.

## Kết nối tới đâu
{: #connections}

| Nơi | Khi nào | Nơi đó biết gì |
|---|---|---|
| Máy chủ Zalo | Khi bạn đăng nhập | Như khi dùng ứng dụng chính thức: tin nhắn, cuộc gọi và việc bạn làm |
| GitHub | Mỗi ngày một lần, và khi bạn tìm bản mới | Một máy có địa chỉ mạng của bạn hỏi bản mới nhất. Tắt được trong **Giới thiệu** |
| Cisco | Một lần, lúc mở đầu tiên | Một máy có địa chỉ mạng của bạn tải OpenH264, dùng cho hình ảnh khi gọi. Tắt được trong **Cuộc gọi** |

## Giữ gì trên máy bạn
{: #kept}

- **Tin nhắn, ảnh và phiên đăng nhập** được mã hóa. Khóa nằm trong kho khóa của hệ thống; máy không có kho khóa thì nằm trong một tệp, và phần cài đặt ghi rõ.
- **Nhật ký lỗi** không chứa tin nhắn, tên, số điện thoại hay mã người dùng, và không bao giờ tự gửi đi.
- **Tệp bạn lưu và cuộc gọi bạn ghi** là tệp thường, không mã hóa. Bên kia không được báo là cuộc gọi đang bị ghi; ở nhiều nước bạn phải hỏi trước.
- **Chữ trong ảnh và PDF** được đọc ngay trên máy, không gửi đi đâu.

## Khi nào Zalo biết thêm
{: #zalo}

- **Dịch tin nhắn** và **chuyển tin thoại thành chữ** do Zalo làm, và chỉ khi bạn bấm.
- **Link bạn gõ** được báo cho Zalo để lấy phần xem trước, kể cả khi bạn chưa gửi. Tắt được trong **Tin nhắn**.
- **Gợi ý nhãn dán** so chữ ngay trên máy. Chỉ khi cả tin trùng một từ trong danh sách, ví dụ "xin chào", Zalo mới biết từ đó. Tắt được trong **Tin nhắn**.

## Người khác biết gì
{: #others}

- Bạn chọn có báo "đã xem" và "đang nhập" hay không. Tắt đi vẫn thấy của người khác.
- Semlz xem lại được tin đã thu hồi nếu tin đó từng tới máy này. Người khác cũng có thể làm vậy với tin của bạn.

## Xóa hết
{: #delete}

Khi đăng xuất, bạn có thể xóa mọi dữ liệu của tài khoản đó trên máy. Khi gỡ trên Windows, trình gỡ hỏi có xóa tất cả không. Cả hai không đụng tới điện thoại hay
dữ liệu ở Zalo.
