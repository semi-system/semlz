---
title: "Đo hiệu năng Semlz và Zalo PC: RAM, CPU, thời gian mở"
description: "Số đo thật trên Windows 10: RAM, CPU, thời gian mở và dung lượng cài của Semlz 27.1.1 và Zalo PC 26.12.20, kèm cách đo và dữ liệu gốc."
permalink: /do-hieu-nang/
other: /en/benchmark/
date: 2026-12-29T20:00:00+07:00
last_modified_at: 2026-12-29
---
{% assign s = site.data.bench.outside.semlz %}{% assign z = site.data.bench.outside.zalo %}{% assign so = s.figures.open %}{% assign zo = z.figures.open %}{% assign a = site.data.bench.inside.hz60.figures %}{% assign b = site.data.bench.inside.hz120.figures %}

[← Semlz](index.md)

Trên cùng một máy Windows 10, khi mở cửa sổ và để yên, **Semlz dùng {% include n.html v=so.private_working_set_mb.median d=0 %} MB RAM trong 1 tiến trình**, còn **Zalo PC dùng
{% include n.html v=zo.private_working_set_mb.median d=0 %} MB trong {% include n.html v=zo.processes.median d=0 %} tiến trình**. Đo ngày 29/12/2026, mỗi ứng dụng 3 lượt.

> Semlz là ứng dụng **không chính thức** và **làm được ít việc hơn** Zalo PC, nên nhẹ hơn một phần cũng vì vậy. Hãy đọc mục
> [Giới hạn của phép đo](#limits) trước khi so sánh.

## Semlz và Zalo PC
{: #compare}

| | Semlz {{ s.version }} | Zalo PC {{ z.version }} |
|---|---|---|
| RAM đang chiếm, như Task Manager | {% include n.html v=so.private_working_set_mb.median d=0 %} MB <small>({% include n.html v=so.private_working_set_mb.lowest d=0 %} – {% include n.html v=so.private_working_set_mb.highest d=0 %})</small> | {% include n.html v=zo.private_working_set_mb.median d=0 %} MB <small>({% include n.html v=zo.private_working_set_mb.lowest d=0 %} – {% include n.html v=zo.private_working_set_mb.highest d=0 %})</small> |
| RAM đã xin hệ thống cấp | {% include n.html v=so.private_mb.median d=0 %} MB <small>({% include n.html v=so.private_mb.lowest d=0 %} – {% include n.html v=so.private_mb.highest d=0 %})</small> | {% include n.html v=zo.private_mb.median d=0 %} MB <small>({% include n.html v=zo.private_mb.lowest d=0 %} – {% include n.html v=zo.private_mb.highest d=0 %})</small> |
| RAM đang chiếm khi thu xuống taskbar | {% include n.html v=s.figures.minimized.private_working_set_mb.median d=0 %} MB <small>({% include n.html v=s.figures.minimized.private_working_set_mb.lowest d=0 %} – {% include n.html v=s.figures.minimized.private_working_set_mb.highest d=0 %})</small> | {% include n.html v=z.figures.minimized.private_working_set_mb.median d=0 %} MB <small>({% include n.html v=z.figures.minimized.private_working_set_mb.lowest d=0 %} – {% include n.html v=z.figures.minimized.private_working_set_mb.highest d=0 %})</small> |
| Bộ nhớ card đồ họa | {% include n.html v=so.graphics_mb.median d=0 %} MB <small>({% include n.html v=so.graphics_mb.lowest d=0 %} – {% include n.html v=so.graphics_mb.highest d=0 %})</small> | {% include n.html v=zo.graphics_mb.median d=0 %} MB <small>({% include n.html v=zo.graphics_mb.lowest d=0 %} – {% include n.html v=zo.graphics_mb.highest d=0 %})</small> |
| Số tiến trình | {% include n.html v=so.processes.median d=0 %} | {% include n.html v=zo.processes.median d=0 %} |
| CPU lúc để yên, tính trên 1 nhân | {% include n.html v=so.cpu_percent_of_a_core.median d=2 %}% <small>({% include n.html v=so.cpu_percent_of_a_core.lowest d=2 %} – {% include n.html v=so.cpu_percent_of_a_core.highest d=2 %})</small> | {% include n.html v=zo.cpu_percent_of_a_core.median d=2 %}% <small>({% include n.html v=zo.cpu_percent_of_a_core.lowest d=2 %} – {% include n.html v=zo.cpu_percent_of_a_core.highest d=2 %})</small> |
| Từ lúc mở tới khi có cửa sổ | {% include n.html v=s.figures.window_ms.median d=0 %} ms <small>({% include n.html v=s.figures.window_ms.lowest d=0 %} – {% include n.html v=s.figures.window_ms.highest d=0 %})</small> | {% include n.html v=z.figures.window_ms.median d=0 %} ms <small>({% include n.html v=z.figures.window_ms.lowest d=0 %} – {% include n.html v=z.figures.window_ms.highest d=0 %})</small> |
| Dung lượng sau khi cài | {{ s.installed_mb }} MB | {{ z.installed_mb }} MB |

Số đầu là giá trị ở giữa của 3 lượt, trong ngoặc là thấp nhất và cao nhất.

## Riêng Semlz
{: #semlz}

Semlz tự đo với dữ liệu giả: 1.000 cuộc trò chuyện, mỗi cuộc 10.000 tin. Mỗi màn hình đo 5 lượt, lấy giá trị ở giữa.

| | Màn 60 Hz | Màn 120 Hz |
|---|---|---|
| Khung hình mỗi giây khi cuộn | {% include n.html v=a.animation_fps.median d=1 %} | {% include n.html v=b.animation_fps.median d=1 %} |
| Khung hình bị trễ | {% include n.html v=a.late_frames_percent.median d=1 %}% | {% include n.html v=b.late_frames_percent.median d=1 %}% |
| Công việc cho một khung hình, 95% số khung | {% include n.html v=a.frame_work_p95_ms.median d=1 %} ms | {% include n.html v=b.frame_work_p95_ms.median d=1 %} ms |
| Chuyển cuộc trò chuyện, 95% số lần | {% include n.html v=a.switch_p95_ms.median d=0 %} ms | {% include n.html v=b.switch_p95_ms.median d=0 %} ms |
| Từ lúc mở tới khi thấy danh sách | {% include n.html v=a.startup_ms.median d=0 %} ms | {% include n.html v=b.startup_ms.median d=0 %} ms |
| RAM đã xin cấp, cửa sổ đang mở | {% include n.html v=a.private_mb_active.median d=0 %} MB | {% include n.html v=b.private_mb_active.median d=0 %} MB |
| RAM đã xin cấp, khi đóng về khay | {% include n.html v=a.private_mb_hidden.median d=0 %} MB | {% include n.html v=b.private_mb_hidden.median d=0 %} MB |

**Hai chỗ chưa đạt mục tiêu của chính Semlz:** RAM khi về khay phải dưới 60 MB, và công việc cho một khung hình phải dưới 4 ms.

## Cách đo
{: #method}

- **Máy:** Intel Core i7-10700, 32 GB RAM, Radeon RX 5700 XT, ổ NVMe, Windows 10 bản 19044, hai màn hình 1920 x 1080 ở 60 và 120 Hz.
- **Thứ tự:** đo xen kẽ, mỗi lúc chỉ mở một ứng dụng. Mở lên, chỉnh cửa sổ về 1100 x 740, để yên 5 phút, đo trong 1 phút, thu xuống taskbar rồi đo lại.
- **Cách lấy số:** cộng mọi tiến trình của ứng dụng, bằng số liệu Windows cho biết về bất kỳ chương trình nào. Không đọc tệp, tin nhắn hay kết nối của Zalo.
- **"RAM đang chiếm"** là phần bộ nhớ riêng nằm trong RAM, cũng là số Task Manager hiện. **"Đã xin cấp"** gồm cả phần chưa dùng tới.

Bạn có thể tự đo lại bằng [script](https://github.com/semi-system/semlz/blob/main/bench/outside.ps1) và xem
[toàn bộ số liệu gốc](https://github.com/semi-system/semlz/blob/main/website/_data/bench.json).

## Giới hạn của phép đo
{: #limits}

- Chỉ một máy, chỉ Windows. **Chưa đo trên Linux.**
- Zalo PC có nhiều chức năng hơn, và ứng dụng làm nhiều việc hơn thì thường tốn hơn.
- Tài khoản không giống nhau: lúc đo Semlz đăng nhập hai tài khoản, Zalo PC một tài khoản.
- Máy vẫn chạy vài chương trình nền khác. Một lượt của Semlz cao hơn hẳn hai lượt kia, và số đó vẫn được giữ trong bảng.
- "Có cửa sổ" chưa chắc là đã hiện xong tin nhắn, ở cả hai ứng dụng.
- Chưa đo lúc gọi điện, xem video, hay sau nhiều giờ sử dụng.
