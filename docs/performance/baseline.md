# Số đo nền, cột mốc 0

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

Trên Windows: `Semlz.exe --demo 1000,10000 --screen 2 --bench ket-qua.json`.
