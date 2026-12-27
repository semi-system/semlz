# Semlz

Ứng dụng nhắn tin cho Windows, Linux và macOS, dùng tài khoản Zalo. Lõi viết bằng Rust, giao diện bằng C++ và Qt 6.

**Không chính thức.** Semlz không liên quan đến VNG hay Zalo và không được họ xác nhận. Nó nói chuyện với một dịch vụ không công bố
giao thức: có thể ngừng chạy bất cứ lúc nào, và tài khoản dùng nó có thể bị hạn chế. Hãy thử bằng tài khoản phụ trước.

Dự án đang được phát triển, chưa có bản phát hành.

## Đã làm được

- Đăng nhập bằng mã QR hoặc số điện thoại, nhiều tài khoản cùng lúc
- Nhắn riêng và nhắn nhóm: chữ, ảnh, tệp, nhãn dán, trả lời, nhắc tên, cảm xúc, thu hồi
- Nghe tin thoại và chuyển thành chữ; hiện danh thiếp, vị trí, tài khoản ngân hàng; tạo nhắc hẹn
- Đã nhận, đã xem, đang nhập; tắt được phần báo cho người khác
- Xem lại tin người khác đã thu hồi, nếu tin đã tới máy
- Tìm kiếm không cần dấu, ghim, nhãn, tắt thông báo
- Thu xuống khay hệ thống; giao diện sáng và tối

Chưa có: gửi tin thoại, phát video trong ứng dụng, gọi điện, quản lý nhóm, đồng bộ lịch sử từ điện thoại, trò chuyện mã hóa đầu cuối.

## Riêng tư

Tin nhắn, ảnh và phiên đăng nhập chỉ nằm trên máy bạn và được mã hóa; khóa nằm trong kho khóa của hệ điều hành. Semlz không có máy
chủ riêng, không thu thập gì, và chỉ kết nối tới máy chủ của dịch vụ. Nhật ký không ghi nội dung, tên hay mã người dùng.

## Dựng

Trên Ubuntu, hoặc WSL:

```bash
bash tools/setup-wsl.sh            # công cụ và Qt 6.10
cmake --preset dev && cmake --build --preset dev
ctest --preset dev
bash tools/check.sh                # mọi kiểm tra
```

Dựng cho Windows từ Linux: `bash tools/setup-windows-cross.sh`, rồi `cmake --preset windows`. CI dựng và kiểm tra trên cả ba hệ điều hành,
xem [build.yml](.github/workflows/build.yml).

## Tìm đường trong mã

| Nơi | Có gì |
|---|---|
| [crates](crates) | Lõi, mỗi việc một thư viện; tầng dưới không biết tầng trên |
| [app](app) | Giao diện |
| [contract](contract/README.md) | Mẫu của từng yêu cầu, phản hồi và khung trao đổi với máy chủ, đã ẩn danh |
| [docs/protocol](docs/protocol/README.md) | Giải thích giao thức |
| [docs/specs](docs/specs), [docs/plans](docs/plans) | Thiết kế và kế hoạch |

## Giấy phép

[Apache 2.0](LICENSE). Qt được dùng theo LGPL 3.0, FFmpeg theo LGPL 2.1. "Zalo" là nhãn hiệu của chủ sở hữu, chỉ nhắc tới để nói về khả năng tương thích.
