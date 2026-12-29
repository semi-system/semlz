---
title: "Semlz: ứng dụng Zalo không chính thức cho Windows và Linux"
description: "Ứng dụng nhắn tin mã nguồn mở, miễn phí, dùng với tài khoản Zalo trên Windows và Linux. Nhiều tài khoản cùng lúc, tin nhắn lưu trên máy bạn."
home: true
other: /en/
seo: { type: WebSite }
date: 2026-12-29T18:00:00+07:00
last_modified_at: 2026-12-29
---

**Semlz** là ứng dụng nhắn tin cho máy tính, dùng với **tài khoản Zalo** bạn đang có. Phần lõi viết bằng Rust, giao diện bằng
C++ và Qt 6, không chạy trên trình duyệt. Mã nguồn mở, miễn phí (Apache-2.0), cho Windows 10, Windows 11 và Linux.

> **Đọc trước khi dùng.** Semlz là ứng dụng **không chính thức**. Điều khoản của Zalo (mục 4.7) không cho phép đăng nhập bằng phần mềm
> khác, nên tài khoản dùng Semlz có thể bị hạn chế, và ứng dụng có thể ngừng chạy bất cứ lúc nào nếu Zalo thay đổi. Hãy thử bằng
> một tài khoản phụ trước.

![Cửa sổ Semlz với danh sách trò chuyện và một cuộc trò chuyện, giao diện sáng](images/chat-light.webp){: width="1100" height="740"}

## Hướng dẫn

- [Zalo cho Linux](zalo-cho-linux.md): cài trên Ubuntu, Debian, Mint, Fedora, Arch.
- [Nhiều tài khoản cùng lúc](nhieu-tai-khoan.md): thêm tài khoản thứ hai và dùng hằng ngày.
- [Đo hiệu năng](do-hieu-nang.md): RAM, CPU, thời gian mở so với Zalo PC.
- [Hỏi đáp](hoi-dap.md): khóa tài khoản, khác Zalo PC thế nào, cách gỡ.
- [Riêng tư](rieng-tu.md): Semlz làm gì với dữ liệu của bạn.

## Làm được gì

- **Nhiều tài khoản cùng lúc**: mọi tài khoản đều nhận tin và cuộc gọi, chuyển qua lại không phải đăng xuất.
- **Có bản cho Linux**: gói `.deb` cho Ubuntu, Debian, Mint, và bản nén cho các hệ khác.
- **Nhắn tin đầy đủ**: ảnh, video, tệp, nhãn dán, tin thoại, trả lời, nhắc tên, thả cảm xúc, thu hồi, bình chọn, ghi chú.
- **Gọi thoại và gọi video**, chia sẻ màn hình (chưa có trên Wayland) và ghi lại cuộc gọi. Gọi nhóm và giữ máy còn mới, chưa thử nhiều.
- **Đọc chữ trong ảnh** ngay trên máy, không gửi ảnh đi đâu. Dịch tin nhắn khi bạn cần.
- **Xem PDF** ngay trong ứng dụng, chép và lưu phần chữ.
- **Đọc ẩn danh**: chọn không báo "đã xem" và "đang nhập" mà vẫn thấy của người khác.

![Cửa sổ Semlz với giao diện tối](images/chat-dark.webp){: width="1100" height="740"}

## Nhẹ tới đâu

Trên cùng một máy, Semlz dùng **{% include n.html v=site.data.bench.outside.semlz.figures.open.private_working_set_mb.median d=0 %} MB RAM**, Zalo PC dùng
**{% include n.html v=site.data.bench.outside.zalo.figures.open.private_working_set_mb.median d=0 %} MB**. Cách đo, giới hạn và số liệu gốc ở trang [đo hiệu năng](do-hieu-nang.md).

## Tin nhắn nằm ở đâu

Tin nhắn, ảnh và phiên đăng nhập được lưu và mã hóa **trên máy của bạn**. Semlz không có máy chủ riêng và không thu thập gì. Xem
trang [riêng tư](rieng-tu.md).

## Cài đặt

- **Windows 10, 11**: tải tệp `setup.exe` ở [trang phát hành](https://github.com/semi-system/semlz/releases/latest). Windows sẽ cảnh báo
  nhà phát hành lạ, vì ứng dụng ký bằng chứng chỉ riêng: bấm **Thông tin thêm**, rồi **Vẫn chạy**.
- **Ubuntu, Debian, Mint**: tải tệp `.deb` rồi chạy `sudo apt install ./semlz_*.deb`.
- **Linux khác**: tải tệp `.tar.gz`, giải nén và chạy `Semlz/semlz`.

Sau đó quét mã QR bằng Zalo trên điện thoại, hoặc đăng nhập bằng số điện thoại.
