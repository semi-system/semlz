---
title: "Zalo cho Linux: cài trên Ubuntu, Debian, Mint, Fedora"
description: "Zalo chưa có bản Linux chính thức. Cách cài Semlz, ứng dụng không chính thức dùng với tài khoản Zalo, trên Ubuntu, Debian, Mint, Fedora, Arch."
permalink: /zalo-cho-linux/
other: /en/zalo-for-linux/
date: 2026-12-29T21:00:00+07:00
last_modified_at: 2026-12-29
---

[← Semlz](index.md)

**Zalo chưa có ứng dụng chính thức cho Linux** (tính tới tháng 12/2026). Bạn có hai cách: dùng [Zalo Web](https://chat.zalo.me) trong trình
duyệt, hoặc dùng một ứng dụng không chính thức như **Semlz**, chạy thẳng trên Linux và không cần Wine hay trình duyệt.

> Semlz là ứng dụng **không chính thức**. Điều khoản của Zalo (mục 4.7) không cho phép đăng nhập bằng phần mềm khác, nên tài khoản có thể bị
> hạn chế. Hãy thử bằng một tài khoản phụ trước. Nếu cần chắc chắn, hãy dùng Zalo Web.

![Cửa sổ Semlz với danh sách trò chuyện và một cuộc trò chuyện](images/chat-dark.webp){: width="1100" height="740"}

## Ubuntu, Debian, Linux Mint
{: #deb}

Tải tệp `.deb` ở [trang phát hành](https://github.com/semi-system/semlz/releases/latest), mở cửa sổ lệnh trong thư mục vừa tải và chạy:

```bash
sudo apt install ./semlz_*_amd64.deb
```

Sau đó mở **Semlz** từ danh sách ứng dụng. Muốn gỡ thì chạy `sudo apt remove semlz`.

## Fedora, Arch và các hệ khác
{: #archive}

Tải tệp `linux-x86_64.tar.gz`, giải nén rồi chạy, không cần cài:

```bash
tar xzf Semlz-*-linux-x86_64.tar.gz
./Semlz/semlz
```

## Chạy được trên hệ nào
{: #systems}

- Máy **64-bit Intel hoặc AMD** (x86_64). Chưa có bản cho ARM.
- Trước mỗi bản phát hành, Semlz được mở thử tự động trên **Ubuntu 22.04, Debian 12, Fedora và Arch Linux** bản mới nhất.
- Mọi thư viện riêng đi kèm trong gói, nên không đụng tới thư viện của hệ thống.

## Điều nên biết trên Linux
{: #notes}

- **Chia sẻ màn hình khi gọi** chạy trên X11, chưa chạy trên Wayland.
- **GNOME** không có khay hệ thống sẵn (riêng Ubuntu đã thêm). Nếu không cài tiện ích AppIndicator, đóng cửa sổ là Semlz thoát hẳn và không nhận tin nữa.
- **Khóa mã hóa** nằm trong kho khóa của hệ thống, như GNOME Keyring hay KWallet. Máy không có kho khóa thì khóa nằm trong một tệp chỉ bạn đọc
  được, và phần cài đặt có ghi rõ.
- **Cập nhật:** Semlz báo khi có bản mới, bạn tải về và cài đè lên. Tin nhắn vẫn còn.
- **Dữ liệu** nằm ở `~/.local/share/semlz`.
- Hiệu năng mới chỉ [đo trên Windows](do-hieu-nang.md), chưa đo trên Linux.
