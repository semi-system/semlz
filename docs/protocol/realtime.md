# WebSocket

## Kết nối

`{zpw_ws[i]}/?zpw_ver=690&zpw_type=23&t={ms hiện tại}`, kèm `Origin`, `Referer`, `User-Agent` và cookie phiên.
Phải có dấu `/` trước `?`, nếu không máy chủ trả 501. **[thật]** Nối lại thì chuyển sang địa chỉ kế tiếp trong
danh sách; mã đóng 3002 nghĩa là máy chủ đó không giữ phiên này. **[một nguồn]**

## Khung

```text
byte 0      phiên bản, luôn 1
byte 1–2    cmd, u16 little-endian
byte 3      subCmd
byte 4…     JSON UTF-8, có thể trống
```

Ví dụ `cmd 510, sub 1` bắt đầu bằng `01 fe 01 01`. **[thật]**

JSON nhận về là `{"key": ..., "encrypt": n, "data": "..."}`. `key` (base64, 16 hoặc 32 byte) chỉ có ở khung đầu tiên,
`cmd 1`, và dùng cho cả kết nối. Kết nối mới có khóa mới.

| `encrypt` | `data` |
|---|---|
| 0 | JSON thường, hoặc chuỗi JSON |
| 1 | base64 → giải nén |
| 2 | base64 (có thể mã hóa phần trăm) → AES-GCM → giải nén |
| 3 | base64 (có thể mã hóa phần trăm) → AES-GCM |

AES-GCM: `iv (16 byte) | dữ liệu kèm (16 byte) | bản mã và thẻ`. IV dài 16 byte, không phải 12. Nén là gzip,
zlib hoặc deflate trần; nhận theo byte đầu. **[thật]** Giới hạn 16 MB sau giải nén.

## Sau khi nối

1. Máy chủ gửi `cmd 1` trước. `error_code` 600 ở đây hoặc ở bất kỳ khung nào là hết phiên. **[đối chiếu]**
2. Nội dung liệt kê hàng đợi ở `data.qCmds` và `data.ctrl_qCmds`: `[{"cmd": 510, "subCmd": 1}]`.
3. Kéo từng hàng đợi được liệt kê bằng chính `cmd, subCmd` đó. Kéo hàng đợi không được liệt kê thì bị
   đóng với mã 3002.

```json
{"first": true, "reqId": "req_0", "lastId": 1, "preIds": []}
```

4. Trả lời có `data.more` khác 0 và `data.lastActionId` thì kéo tiếp với `first: false, lastId: <lastActionId>`. Dừng khi
   `more` là 0 hoặc `lastActionId` không đổi. **[đối chiếu]**
5. Nối lại thì bắt đầu từ `lastActionId` đã lưu, `first: false`.

`more` có thể là số, chuỗi hoặc boolean; `lastActionId` có thể là số hoặc chuỗi. Giữ dạng chuỗi khi lưu.

## Lệnh cần ở cột mốc 1

| cmd | Nghĩa |
|---|---|
| 1 | Khóa và danh sách hàng đợi |
| 2 / sub 1 | Nhịp tim, thân `{"eventId": <ms>}` |
| 501, 521 | Tin mới: riêng, nhóm |
| 510, 511 | Trả lời kéo tin: riêng, nhóm |
| 502, 522 | Trạng thái đã nhận, đã xem (bỏ qua ở cột mốc 1) |

Hàng đợi máy chủ liệt kê cho hồ sơ 23 ngày 2026-12-26: 510/1, 511/1, 513/0, 516/0, 518/0, 603/1, 610/1, 611/1. Mọi trang đều
có `msgs`, `groupMsgs`, `delivereds`, `seens`, `clearUnreads`, `lastActionId`, `more`; các hàng 603, 610, 611 có `reacts` và `reactGroups`.
**[thật]**

Tin nằm ở `data.msgs` (riêng) và `data.groupMsgs` (nhóm). Lệnh lạ thì bỏ qua, không đóng kết nối.

## Nhịp tim và phát hiện mất nối

- Gửi `cmd 2` mỗi 90 giây; máy chủ có thể đề nghị qua `pingInterval` (ms), ta giữ trong 30–150 giây. **[một nguồn]**
- Im lặng 30 giây thì gửi ping của WebSocket; im lặng 75 giây thì coi là đứt.
- Đồng hồ tường nhảy hơn đồng hồ đơn điệu quá 15 giây nghĩa là máy vừa ngủ dậy: nối lại ngay.
- Nối lại sau 1, 2, 4… tối đa 30 giây, có độ lệch ngẫu nhiên; về 1 giây khi đã trực tuyến được 10 giây.
