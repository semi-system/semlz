# Semlz: thiết kế client Zalo đa nền tảng

- Ngày: 2026-12-26
- Trạng thái: đã duyệt 2026-12-26
- Tên ứng dụng: Semlz (người dùng chọn). Tên chỉ khai báo ở `branding.cmake`; các module dùng tiền tố trung tính `im-` để đổi tên không phải sửa mã.

## 1. Mục đích

Một client Zalo viết mới hoàn toàn cho Windows, Linux và macOS: nhẹ, nhanh, chia module rõ ràng, dùng mỗi ngôn ngữ ở chỗ nó mạnh.

### Người dùng đã quyết định

- Viết mã mới, chỉ theo logic của ctdozlite và zalux-r.
- Lõi Rust, giao diện C++/Qt 6 (phương án C).
- Mỗi chức năng là một module riêng.
- Phần phiên đăng nhập phải cho phép nhiều tài khoản đăng nhập đồng thời về sau.
- Biên dịch trong WSL.
- Giấy phép Apache-2.0. Mọi thay đổi trên GitHub đi qua pull request.
- Ưu tiên độ mượt: vẽ bằng GPU, mặc định bám theo tốc độ quét của màn hình đang dùng; phần cài đặt cho phép chọn mức khác.
- Video giải mã bằng FFmpeg trên cả ba hệ điều hành (bản LGPL rút gọn, liên kết động); toàn ứng dụng sau khi cài không quá 100 MB.
- Đăng nhập bằng mã QR hoặc số điện thoại kèm mật khẩu, chọn ở thanh bên trái. Mật khẩu không bao giờ được lưu.
- Khung chính gồm thanh dọc, danh sách hội thoại, khung chat và cột thông tin, theo các bản phác duyệt ngày 2026-12-26. Nút nào chưa hoạt động thì chưa hiện.
- Xem lại được tin đã thu hồi (quyết định sau, thay cho mục 12.3). Tin hiện là đã thu hồi, bấm mới thấy nội dung. Chỉ có nội dung nếu tin đã tới máy này trước khi bị thu hồi.
- Chừa chỗ cho các tùy chọn riêng tư thêm dần về sau, ví dụ ẩn "đã xem" một chiều (vẫn thấy người khác đã xem) và ẩn/hiện
  tin đã thu hồi. Vì vậy: việc báo cho người khác luôn tách khỏi việc hiển thị trên máy mình, và mọi tùy chọn nằm ở một chỗ
  (`Preferences`). Người dùng yêu cầu ngày 2026-12-27.
- Tải dần (lazy loading) ở mọi chỗ có thể, và khung chờ (skeleton) khi dữ liệu chưa về.

Mọi điểm khác trong tài liệu là đề xuất của người thiết kế. Những điểm đáng xem lại nhất nằm ở mục 12.

### Mục tiêu

1. Dùng thay Zalo PC cho việc nhắn tin hằng ngày.
2. Đạt ngân sách hiệu năng ở mục 8, đo bằng bộ nhớ thực cấp phát.
3. Lõi chạy và kiểm thử được mà không cần giao diện.
4. Thêm tài khoản thứ hai mà không phải sửa module chức năng nào.

### Không làm

- Gửi hàng loạt, tự động kết bạn, quét thành viên nhóm, nuôi tài khoản.
- Mini app, ví, Nhật ký, zCloud trả phí.
- Bản di động.

### Coi là thất bại nếu

- Có trình duyệt nhúng (Qt WebEngine, WebView) trong gói cài.
- RAM trông thấp chỉ nhờ ép hệ điều hành đẩy bộ nhớ ra ngoài.
- Dữ liệu của tài khoản này lọt sang tài khoản khác.
- Phải sửa giao diện mới kiểm thử được giao thức.

## 2. Ràng buộc

- **Điều khoản Zalo:** Điều 4.7 cấm đăng nhập bằng phần mềm bên thứ ba chưa được chấp thuận. Tài khoản có thể bị hạn chế, nên dùng tài khoản phụ khi phát triển.
- **Giấy phép tham chiếu:** ctdozlite là MIT/Apache-2.0, zalux-r là GPL-3.0. Quy trình ở mục 9.
- **Qt:** chỉ dùng module có giấy phép LGPL-3.0 và liên kết động.
- **Giao thức không công khai:** Zalo có thể đổi bất cứ lúc nào, nên phần giao thức phải thay được mà không đụng giao diện.
- **Mã hóa đầu cuối:** cả hai dự án tham chiếu đều gửi tin với cờ `isE2EE = 0`. Bản đầu chỉ nhận biết hội thoại mã hóa đầu cuối và báo rõ là chưa hỗ trợ.
- **Máy phát triển:** WSL Ubuntu 26.04, 16 luồng, còn 14 GB đĩa. Có Rust 1.99.1, GCC 15.2, Clang 21. Thiếu CMake, Ninja, Qt; kho Ubuntu có CMake 4.2.3 và Qt 6.10.2.
- **macOS** không dựng được từ WSL.

## 3. Các phương án đã xét

| Phương án | Được | Mất |
|---|---|---|
| A. Toàn Rust, giao diện GPUI | Một hệ thống build | GPUI còn mới, cần GPU, phải tự làm nhiều thành phần |
| B. Toàn C++, Qt 6 | Giao diện chín | Phải tự giữ an toàn bộ nhớ khi đọc dữ liệu mạng |
| **C. Lõi Rust, giao diện C++/Qt 6 (đã chọn)** | Lõi an toàn, giao diện chín | Hai hệ thống build, thêm lớp nối |

Chọn C vì phần đọc dữ liệu không tin cậy nằm trong Rust, còn hiển thị chữ, nhận chữ từ bộ gõ và danh sách dài do Qt lo.

## 4. Kiến trúc

```text
┌──────────────── Giao diện: C++20 + QML ────────────────┐
│ login │ chat │ contacts │ settings │ call │ platform    │
└───────────────▲───────────────────────┬────────────────┘
        ảnh chụp dữ liệu có kiểu       lệnh có kiểu
┌───────────────┴──── im-bridge ────────▼────────────────┐
│ im-engine: quản lý tài khoản, điều phối, gom thay đổi   │
├────────────────────────────────────────────────────────┤
│ im-auth │ im-chat │ im-contacts │ im-sync │ im-media │ im-call │
├────────────────────────────────────────────────────────┤
│ im-transport │ im-store │ im-codec                      │
├────────────────────────────────────────────────────────┤
│ im-crypto │ im-model                                    │
└────────────────────────────────────────────────────────┘
```

### Module Rust

| Module | Trách nhiệm | Không được làm |
|---|---|---|
| `im-model` | Kiểu dữ liệu, định danh, mã lỗi | Vào/ra |
| `im-crypto` | AES-CBC/GCM, chữ ký, mã hóa tham số, mật mã đồng bộ | Vào/ra, giữ trạng thái phiên |
| `im-transport` | HTTP, proxy, khung WebSocket, nối lại | Hiểu nội dung tin nhắn |
| `im-store` | SQLite mã hóa, nâng cấp lược đồ, tìm kiếm | Gọi mạng |
| `im-codec` | Opus, H.264, micro, loa, camera | Biết về Zalo |
| `im-auth` | Đăng nhập QR hoặc mật khẩu, danh tính thiết bị, lưu và khôi phục phiên | Giữ biến toàn cục |
| `im-chat` | Hội thoại, tin nhắn, cảm xúc, đã xem, hàng đợi tin | Vẽ giao diện |
| `im-contacts` | Bạn bè, nhóm, tên gợi nhớ | |
| `im-sync` | Đồng bộ lịch sử từ điện thoại | |
| `im-media` | Tải lên/xuống, cache đĩa, giải mã ảnh | |
| `im-call` | Báo hiệu, trung chuyển, RTP/SRTP, bộ đệm trễ | |
| `im-engine` | Vòng đời tài khoản, nối các module | Chứa logic giao thức |
| `im-bridge` | Chuyển kiểu giữa Rust và C++ | Chứa nghiệp vụ |

### Luật phụ thuộc

1. Module chỉ phụ thuộc vào tầng thấp hơn.
2. Các module cùng tầng chức năng không gọi nhau. `im-engine` nối chúng lại.
3. Không module Rust nào dưới `im-bridge` biết đến Qt.
4. CI đọc `cargo metadata` và báo lỗi nếu vi phạm ba luật trên.

### Phía C++

- `app/`: khởi động, vòng đời cửa sổ.
- `models/`: `QAbstractListModel` cho danh sách hội thoại và tin nhắn.
- `ui/`: mỗi màn hình là một module QML riêng, biên dịch trước.
- `platform/`: khay hệ thống, thông báo, khởi động cùng máy; mỗi hệ điều hành một tệp cài đặt.

## 5. Phiên đăng nhập và nhiều tài khoản

Đơn vị trung tâm là `AccountSession`. Mỗi tài khoản đang đăng nhập có đúng một đối tượng này, và không trạng thái nào của tài khoản nằm ngoài nó.

```text
Engine
 ├─ dùng chung: runtime tokio, luồng giải mã, bộ nhớ kết nối TLS, trần cache RAM
 └─ accounts: AccountId → AccountSession
      ├─ AccountSession A  (foreground)
      └─ AccountSession B  (background)

AccountSession
 ├─ identity      mã thiết bị riêng, thời điểm chạy đầu, hồ sơ phiên
 ├─ credentials   khóa phiên và cookie, xóa khỏi RAM khi hủy
 ├─ endpoints     danh sách máy chủ do Zalo trả về
 ├─ store         tệp cơ sở dữ liệu riêng, khóa riêng
 ├─ realtime      một WebSocket riêng
 ├─ services      chat, contacts, sync, media, call
 └─ cancel        một tín hiệu dừng cho mọi tác vụ con
```

### Quy tắc

1. **Không biến toàn cục cho dữ liệu tài khoản.** zalux-r giữ kho cookie và lõi trong biến `static`, nên không chạy song song được. CI chặn `static` có trạng thái thay đổi trong các module chức năng.
2. **Mọi lệnh và sự kiện đều mang `AccountId`.** Giao diện không bao giờ gửi lệnh "cho tài khoản hiện tại".
3. **Cookie do phiên tự gắn vào từng yêu cầu.** HTTP client dùng chung không có kho cookie.
4. **Danh tính thiết bị tạo một lần cho mỗi tài khoản** rồi giữ nguyên qua các lần khởi động.
5. **Hủy phiên là hủy trọn gói:** phát `cancel`, chờ tác vụ con kết thúc, đóng cơ sở dữ liệu, xóa khóa. Kết quả đến muộn bị bỏ vì phiên sở hữu nó không còn.

### Vòng đời

```text
Trống → ChờQuétQR → ChờXácNhận → ĐangKếtNối → TrựcTuyến ⇄ MấtMạng
                                      │              │
                                      └── HếtHạn ◄───┘  (giữ lịch sử, mời quét lại)
```

- `LoginAttempt` tách khỏi `AccountSession`. Chỉ khi biết mã tài khoản mới tạo hoặc mở phiên, nên thêm tài khoản B không ảnh hưởng tài khoản A.
- Đăng nhập lại tài khoản đã có thì dùng lại phiên và dữ liệu cũ.
- Hết hạn khác với mất mạng: chỉ mã lỗi xác thực của máy chủ mới chuyển sang `HếtHạn`.
- Đăng xuất giữ lịch sử trên máy. Xóa dữ liệu là lệnh riêng, có hỏi lại.

### Chế độ nền

Tài khoản không mở trên màn hình vẫn giữ WebSocket và ghi tin mới vào cơ sở dữ liệu, nhưng không giữ danh sách tin hay ảnh trong RAM. Cuộc gọi đến vẫn đổ chuông. Toàn ứng dụng chỉ có một cuộc gọi tại một thời điểm.

### Lưu trên đĩa

```text
<thư mục dữ liệu>/
  accounts.json                danh sách tài khoản, không chứa bí mật
  accounts/<AccountId>/
    store.db                   SQLite mã hóa
    session.bin                phiên đã mã hóa
    media/                     cache ảnh và tệp
```

- `AccountId` là mã ngẫu nhiên cục bộ, không phải mã Zalo, để đường dẫn không lộ danh tính.
- Khóa của `store.db` và `session.bin` nằm trong kho khóa hệ điều hành, mỗi tài khoản một mục: Credential Manager, Keychain hoặc Secret Service.
- Linux không có Secret Service: lưu khóa trong tệp quyền `0600` và báo cho người dùng biết mức bảo vệ thấp hơn.

### Hồ sơ phiên

`SessionProfile` gom loại client, phiên bản giao thức và chuỗi nhận dạng vào một chỗ. Mặc định dùng hồ sơ máy tính (loại 23), giống zalux-r, vì hỗ trợ gọi nhóm. ctdozlite dùng hồ sơ web (loại 30) và phải nâng cấp phiên mới gọi nhóm được. Hệ quả: theo tài liệu của các dự án khác, Zalo chỉ cho một phiên máy tính mỗi tài khoản, nên Zalo PC sẽ bị đăng xuất.

### Bài kiểm thử bắt buộc

Hai tài khoản giả chạy đồng thời với máy chủ giả, gửi nhận xen kẽ, rồi hủy một phiên giữa chừng. Không yêu cầu nào mang nhầm cookie, không dòng nào nằm sai cơ sở dữ liệu, phiên còn lại không gián đoạn.

## 6. Lớp nối và luồng dữ liệu

Dùng `cxx` để kiểu dữ liệu được kiểm tra ở cả hai phía khi biên dịch, và Corrosion để CMake gọi Cargo. Không dùng `cxx-qt`, để lõi không dính Qt.

- **Lệnh** (C++ → Rust): hàm có kiểu, trả về ngay một mã yêu cầu, không bao giờ chờ mạng.
- **Thay đổi** (Rust → C++): lõi đánh dấu đối tượng nào đã đổi rồi đánh thức giao diện một lần. Giao diện lấy bản mới nhất của những gì đang hiển thị. Tin đến dồn dập chỉ tạo một lần cập nhật mỗi khung hình, và hàng đợi không phình vô hạn như kênh sự kiện của zalux-r.
- **Không JSON qua lớp nối.** JSON của Zalo được chuyển thành kiểu rõ ràng ngay khi nhận.
- **Lỗi:** mã lỗi có kiểu, giao diện dịch sang tiếng Việt. Panic trong Rust bị chặn tại lớp nối và ghi nhật ký.

Gửi một tin nhắn:

1. Giao diện gửi `send_text(account, conversation, text)`.
2. Lõi ghi tin trạng thái "đang gửi" vào cơ sở dữ liệu; giao diện hiện ngay.
3. Lõi gửi HTTP. Thành công thì gắn mã máy chủ; thất bại thì chuyển "lỗi, bấm gửi lại".
4. Bản sao của tin quay về qua WebSocket được gộp theo mã phía client, không tạo dòng thứ hai.
5. Hết thời gian chờ mà không rõ kết quả thì không tự gửi lại, để tránh gửi trùng.

Khi nối lại mạng: chờ tăng dần có độ lệch ngẫu nhiên, kéo tiếp hàng đợi từ mã cuối đã lưu, rồi lấp khoảng trống lịch sử nhóm.

## 7. Lưu trữ

- SQLite mã hóa bằng SQLCipher, chế độ WAL. Một luồng ghi, hai kết nối đọc cho mỗi tài khoản đang mở, một kết nối cho tài khoản nền.
- Bảng chính: `conversations`, `messages`, `reactions`, `attachments`, `contacts`, `groups`, `group_members`, `cursors`, `drafts`, `deleted`.
- Cột có kiểu cho mọi thứ cần hiển thị. Tin thuộc loại chưa biết giữ nguyên nội dung gốc trong một cột, để bản sau đọc lại được.
- Tin nhắn sắp theo `(thời gian, mã tin)`. Mỗi tin là duy nhất theo mã máy chủ hoặc mã phía client trong một hội thoại.
- Tìm kiếm bằng FTS5, bỏ dấu tiếng Việt, gồm cả "đ" thành "d".
- Mỗi lần nâng lược đồ chạy trong một giao dịch và có bài kiểm thử từ phiên bản trước.

## 8. Hiệu năng

### Ngân sách

Đây là mục tiêu đề xuất, chưa phải số đo. Cột mốc 0 sẽ đo khung ứng dụng rỗng và chỉnh lại nếu cần.

| Chỉ số | Mục tiêu |
|---|---|
| Bộ nhớ riêng khi đang dùng, 1.000 hội thoại | ≤ 150 MB |
| Bộ nhớ riêng khi thu xuống khay | ≤ 60 MB |
| Mỗi tài khoản nền thêm vào | ≤ 10 MB |
| Mở ứng dụng đến lúc thấy danh sách hội thoại | ≤ 1 giây |
| Chuyển hội thoại, p95 | ≤ 100 ms |
| Cuộn hội thoại 10.000 tin | Đúng tốc độ quét của màn hình; công việc mỗi khung p95 ≤ 4 ms, đủ cho 240 Hz |
| CPU khi rảnh | < 0,5% một nhân |
| Kích thước sau khi cài | ≤ 100 MB |

Đo bằng Private Bytes (Windows), PSS (Linux) và physical footprint (macOS).

### Cách đạt

- Giao diện chỉ giữ tối đa 200 tin quanh vị trí đang xem; phần còn lại ở SQLite.
- Danh sách ảo hóa: chỉ tạo phần tử đang hiển thị và dùng lại chúng.
- Tải dần: tin nhắn theo trang 50 tin; ảnh, nhãn dán và tệp chỉ tải khi cuộn tới gần; màn hình, hộp thoại và menu chỉ tạo khi mở.
- Khung chờ chỉ hiện khi phải chờ quá 150 ms, để thao tác nhanh không bị nháy.
- Ảnh giải mã theo kích thước hiển thị, ngoài luồng giao diện. Trần 48 MB toàn ứng dụng, giảm còn 8 MB khi ẩn.
- Thu xuống khay thì hủy cây giao diện; lõi vẫn chạy.
- Nhịp vẽ do màn hình quyết định (đồng bộ dọc), kể cả khi chuyển cửa sổ sang màn hình khác.
- Không vẽ lại theo đồng hồ. Ảnh động dừng khi ra khỏi vùng nhìn.
- QML biên dịch trước, logic nằm ở C++ và Rust.

CI chạy bộ đo với dữ liệu giả và báo lỗi khi vượt ngân sách quá 10%.

## 9. Quy trình "chỉ theo logic"

1. Đọc nguồn tham chiếu và ghi hành vi vào `docs/protocol/`: điểm cuối, trường, thứ tự, trường hợp lỗi. Không chép mã.
2. Ưu tiên tài liệu và mã của ctdozlite. Chỉ dùng zalux-r để đối chiếu hành vi.
3. Viết mã từ `docs/protocol/`, với cấu trúc và tên gọi của riêng dự án này.
4. Kiểm chứng bằng vector kiểm thử và phiên thật của người dùng.

Cách này giảm rủi ro giấy phép nhưng không phải "phòng sạch" đúng nghĩa, vì cùng một người đọc nguồn và viết mã. Nếu định phát hành thương mại, cần hỏi luật sư.

## 10. Kiểm thử và build

- **Tự động:** vector mật mã, khung WebSocket, máy chủ Zalo giả, nâng cấp cơ sở dữ liệu, hai tài khoản song song, mô hình danh sách phía C++. CI không gọi máy chủ thật.
- **Thủ công, cần người dùng:** quét QR bằng tài khoản phụ; gõ tiếng Việt bằng UniKey, EVKey, Fcitx5, IBus và bộ gõ macOS.
- **Nhật ký** không chứa nội dung tin, cookie, khóa hay số điện thoại; có bài kiểm thử cho việc này.
- **Linux:** dựng và chạy trong WSL.
- **Windows và macOS:** GitHub Actions. Cần một kho GitHub và người dùng đồng ý trước khi tạo.
- CI quét gói cài và báo lỗi nếu có Qt WebEngine hoặc thư viện webview.

## 11. Thứ tự làm

Dự án gồm nhiều phần độc lập. Mỗi cột mốc có kế hoạch riêng và kết thúc bằng thứ chạy được.

| Cột mốc | Nội dung | Xong khi |
|---|---|---|
| 0. Nền móng | Khung dự án, lớp nối, CI, bộ đo, cửa sổ rỗng | Lệnh đi về qua lớp nối; có số đo nền; dựng được trên ba hệ điều hành |
| 1. Nhắn tin cơ bản | Đăng nhập QR, `AccountSession`, realtime, danh sách hội thoại, gửi nhận chữ, lưu mã hóa | Nhắn tin thật được; mở lại không cần quét; qua bài kiểm thử hai tài khoản |
| 2. Dùng hằng ngày | Ảnh, tệp, nhãn dán, trả lời, cảm xúc, thu hồi, nhắc tên, tìm kiếm, thông báo, khay, cài đặt (gồm giới hạn khung hình: theo màn hình, 60, 120, không giới hạn). Sau đó, nếu máy chủ cho phép: tin thoại, nhãn hội thoại, ghim, nhắc hẹn, danh thiếp, chụp màn hình, định dạng chữ, khóa ứng dụng | Dùng thay Zalo PC cho việc nhắn tin |
| 3. Nhiều tài khoản và danh bạ | Giao diện thêm và chuyển tài khoản, bạn bè, nhóm và quyền trong nhóm, đồng bộ từ điện thoại | Hai tài khoản cùng nhận tin |
| 4. Gọi điện | Thoại 1-1, video 1-1, rồi gọi nhóm | Gọi được với điện thoại dùng Zalo chính thức |
| 5. Phát hành | Bộ cài, ký số, tự cập nhật | Cài và nâng cấp được trên ba hệ điều hành |

Lõi hỗ trợ nhiều tài khoản từ cột mốc 1; cột mốc 3 chỉ thêm giao diện.

## 12. Các quyết định cần người dùng xem lại

1. Hồ sơ phiên máy tính làm mặc định, nên Zalo PC bị đăng xuất.
2. Gọi điện làm sau cùng trong các tính năng.
3. ~~Không có tính năng xem tin đã thu hồi.~~ Người dùng đã chọn có.
4. Giao diện nhiều tài khoản ở cột mốc 3.
5. Windows và macOS dựng trên GitHub Actions.

## 13. Để người viết mã tự quyết

Tên hàm và tệp, chi tiết lược đồ, thư viện phụ trợ, bố cục chi tiết từng màn hình (sẽ có bản phác để duyệt ở đầu cột mốc 1), và cách chia kiểm thử.
