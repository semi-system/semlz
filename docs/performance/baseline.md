# Số đo hiệu năng

## Cột mốc 1, sau khi có màn hình đăng nhập và nhắn tin

Đo ngày 2026-12-26 trên cùng máy Windows với cột mốc 0, trung vị ba lượt, màn hình 120 Hz. Lúc đo máy còn chạy
game, nên cột "khung trễ" có nhiễu.

| Chỉ số | Ngân sách | Kết quả |
|---|---|---|
| Khung hình/giây khi cuộn | theo màn hình | 119,7 |
| Khung trễ | 1 % | 1,1 (ba lượt: 0,3 / 1,7 / 1,1) |
| Công việc mỗi khung, p95 | 4 ms | 1,5 |
| Bộ nhớ khi đang dùng | 150 MB | 94 |
| Bộ nhớ khi thu xuống khay | 60 MB | 46 |
| Mở đến lúc thấy danh sách | 1.000 ms | 341 |
| Chuyển hội thoại, p95 | 100 ms | 10 |
| Thêm một tài khoản nền, 1.000 hội thoại (Linux) | 10 MB | 3,2 |

Gói Windows: 59 MB sau giải nén.

Bộ nhớ thấp hơn cột mốc 0 vì **bài đo cũ báo quá cao**: nó chạy trọn trong một sự kiện, nên Qt chưa kịp hủy các
dòng tin của hội thoại trước, khoảng 0,65 MB mỗi lần chuyển. Đổi hội thoại 800 lần liên tiếp thì bộ nhớ đứng ở
93 MB, không tăng nữa.

# Số đo nền, cột mốc 0

Các số bộ nhớ và công việc mỗi khung trong phần này cao hơn thực tế, vì lý do nêu ở trên.

Đo ngày 2026-12-26, bản release, dữ liệu mẫu 1.000 hội thoại × 10.000 tin, cửa sổ 1100×740.
Không gọi hàm nào ép nhả bộ nhớ trước khi đo.

## Windows 10, máy thật

Intel i7-10700, Radeon RX 5700 XT, Direct3D 11, hai màn hình 1920×1080: màn hình chính 60 Hz,
màn hình phụ 120 Hz. Cột 120 Hz là trung vị của ba lượt, cột 60 Hz là một lượt. Bộ nhớ là Private Bytes.

| Chỉ số | Ngân sách | 120 Hz | 60 Hz |
|---|---|---|---|
| Khung hình/giây khi cuộn | theo màn hình | 119,7 | 59,7 |
| Khung trễ | 1 % | 0 | 0 |
| Công việc mỗi khung, p95 | 4 ms | 2,2 | 1,6 |
| Công việc mỗi khung, p99 | 8,3 ms | 3,1 | 2,3 |
| Bộ nhớ khi đang dùng | 150 MB | 126 | 124 |
| Bộ nhớ khi thu xuống khay | 60 MB | 58 | 59 |
| Mở đến lúc thấy danh sách | 1.000 ms | 260 | 206 |
| Chuyển hội thoại, p95 | 100 ms | 12 | 17 |

Gói cài: 48 MB sau giải nén (Qt 45 MB, ứng dụng 0,5 MB), 13 MB khi nén xz.

### Bám đúng tốc độ quét

Với cấu hình mặc định của Qt, cửa sổ trên màn hình 120 Hz chỉ đạt 60 khung/giây khi màn hình
chính là 60 Hz: lần chờ lúc hiện khung bám theo màn hình chính. `app/platform/FramePacing.cpp`
bỏ lần chờ đó và lấy nhịp từ màn hình đang chứa cửa sổ. `late_frames_percent` trong ngân sách
giữ cho lỗi này không quay lại.

## Linux (WSL2)

Trung vị ba lượt, Qt 6.10.2, Mesa 26.0.8. Bộ nhớ là PSS. WSL giới hạn cửa sổ ở 60 Hz.

| Chỉ số | Ngân sách | Vẽ bằng CPU | OpenGL (llvmpipe) |
|---|---|---|---|
| Bộ nhớ khi đang dùng | 150 MB | 97 | **238** |
| Bộ nhớ khi thu xuống khay | 60 MB | **87** | **215** |

Số in đậm vượt ngân sách. OpenGL trong WSL kéo theo trình giả lập GPU của Mesa (khoảng 140 MB),
nên không đại diện cho máy Linux thật. Khi ở khay, heap chỉ còn dùng 10 MB; khoảng 30 MB là vùng đã
giải phóng nhưng glibc giữ lại vì phân mảnh. Cần đo lại trên một máy Linux có GPU.

## macOS

Chưa kiểm chứng.

## Cách đo lại

    python3 bench/measure.py --binary ~/build/semlz/cmake/release/semlz --out /tmp/result.json

Trên Windows: `Semlz.exe --demo 1000,10000 --screen 1 --bench ket-qua.json`. `--screen` chọn màn hình;
cửa sổ đo không giành bàn phím của ứng dụng khác.
