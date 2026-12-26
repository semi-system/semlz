# Số đo nền, cột mốc 0

Đo ngày 2026-12-26, bản release, dữ liệu mẫu 1.000 hội thoại × 10.000 tin, cửa sổ 1100×740.
Trung vị của ba lượt chạy lần lượt, không có việc khác chạy cùng.

Máy: Intel i7-10700, WSL2 (kernel 6.18), Ubuntu 26.04, Qt 6.10.2, Mesa 26.0.8.
Bộ nhớ là PSS của tiến trình. Không gọi hàm nào ép nhả bộ nhớ trước khi đo.

| Chỉ số | Ngân sách | Vẽ bằng CPU | OpenGL (llvmpipe) |
|---|---|---|---|
| Bộ nhớ khi đang dùng | 150 MB | 97 | **238** |
| Bộ nhớ khi thu xuống khay | 60 MB | **87** | **215** |
| Mở đến lúc thấy danh sách | 1.000 ms | 81 | 193 |
| Chuyển hội thoại, p95 | 100 ms | 22 | 20 |
| Khung hình khi cuộn, p95 | 16,7 ms | 16,7 | 16,6 |
| CPU khi rảnh | 0,5 % | 0,07 | 0,07 |

Số in đậm vượt ngân sách.

## Vì sao vượt

- **OpenGL:** WSL không có GPU thật ở đây, Mesa giả lập bằng CPU và nạp cả LLVM. Phần tăng thêm
  khoảng 140 MB là của trình điều khiển, không phải của ứng dụng. Số này không đại diện cho
  Windows, macOS hay Linux có GPU; phải đo trên máy thật.
- **Khay hệ thống:** sau khi hủy giao diện, heap còn dùng thật 10 MB; khoảng 30 MB là vùng đã giải
  phóng nhưng glibc giữ lại vì phân mảnh. Đổi ngưỡng hay số arena của glibc không giúp được.

## Cách đo lại

    python3 bench/measure.py --binary ~/build/semlz/cmake/release/semlz --out /tmp/result.json

Đặt `QT_QUICK_BACKEND=software` để vẽ bằng CPU.
