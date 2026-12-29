---
title: "Hỏi đáp về Semlz: an toàn, khóa tài khoản, Zalo PC"
description: "Dùng Semlz có bị khóa tài khoản Zalo không, tin nhắn lưu ở đâu, khác Zalo PC thế nào, có miễn phí không và gỡ ra sao."
permalink: /hoi-dap/
other: /en/faq/
date: 2026-12-29T21:00:00+07:00
last_modified_at: 2026-12-29
faq:
  - q: "Semlz có phải của Zalo không?"
    a: "Không. Semlz do semi-system phát triển, không thuộc và không được VNG hay Zalo xác nhận."
  - q: "Dùng Semlz có bị khóa tài khoản không?"
    a: "Có thể. Điều khoản của Zalo (mục 4.7) không cho phép đăng nhập bằng phần mềm chưa được chấp thuận, nên tài khoản có thể bị hạn chế. Không ai hứa trước được, vì vậy hãy thử bằng một tài khoản phụ."
  - q: "Semlz có miễn phí không?"
    a: "Có. Semlz miễn phí, không quảng cáo, và mã nguồn mở theo giấy phép Apache-2.0."
  - q: "Tin nhắn của tôi lưu ở đâu?"
    a: "Trên máy của bạn, có mã hóa. Semlz không có máy chủ riêng và không thu thập gì. Tin nhắn vẫn đi qua máy chủ của Zalo như khi dùng ứng dụng chính thức. Xem thêm trang [riêng tư](/rieng-tu/)."
  - q: "Semlz khác Zalo PC ở điểm nào?"
    a: "Semlz nhẹ hơn, dùng được nhiều tài khoản cùng lúc và có bản cho Linux. Zalo PC là ứng dụng chính thức và có nhiều chức năng hơn. Số đo cụ thể ở trang [đo hiệu năng](/do-hieu-nang/)."
  - q: "Dùng song song Semlz và Zalo PC được không?"
    a: "Với cùng một tài khoản thì không: đăng nhập vào Semlz sẽ đăng xuất tài khoản đó khỏi Zalo PC. Zalo trên điện thoại vẫn chạy bình thường."
  - q: "Sao Windows cảnh báo khi cài?"
    a: "Semlz được ký bằng chứng chỉ riêng, không mua của một hãng cấp chứng chỉ, nên Windows không nhận ra nhà phát hành. Hãy chỉ tải từ trang phát hành trên GitHub, bấm Thông tin thêm rồi Vẫn chạy."
  - q: "Lấy tin nhắn cũ về máy được không?"
    a: "Được, nếu điện thoại còn giữ. Bấm lấy tin cũ trong Semlz rồi đồng ý trên điện thoại. Bạn cũng có thể chuyển tin từ một máy tính có Semlz sang máy khác trong cùng mạng."
  - q: "Gỡ Semlz thế nào?"
    a: "Trên Windows, gỡ như mọi ứng dụng khác, và trình gỡ sẽ hỏi có xóa luôn dữ liệu không. Trên Ubuntu hay Debian, chạy sudo apt remove semlz. Tin nhắn trên điện thoại không bị ảnh hưởng."
---

[← Semlz](index.md)

Semlz là ứng dụng **không chính thức** dùng với tài khoản Zalo trên Windows và Linux. Dưới đây là những câu hay được hỏi.

{% for item in page.faq %}
## {{ item.q }}

{{ item.a }}
{% endfor %}
