# Ảnh, tệp và nhãn dán

## Loại tin

`msgType` cho biết loại. `content` là đối tượng hoặc chuỗi JSON; `content.params` cũng vậy. **[đối chiếu]**

| `msgType` | Loại | Số khi trích dẫn |
|---|---|---|
| `webchat`, `chat.text` | chữ | 1 |
| `chat.photo` | ảnh | 32 |
| `chat.sticker` | nhãn dán | 36 |
| `chat.doodle` | ảnh vẽ tay, xử lý như ảnh | 37 |
| `chat.recommended` | liên kết, danh thiếp, hoặc thông báo cuộc gọi | 38 |
| `chat.link` | liên kết | 40 |
| `chat.video.msg`, `chat.video` | video | 44 |
| `chat.voice` | tin thoại | 31 |
| `share.file`, `chat.file` | tệp | 46 |
| `chat.gif` | ảnh động | 49 |

Loại khác lưu nguyên văn và hiện dòng thay thế.

### Trường trong `content`

| Thứ cần | Lấy từ, theo thứ tự |
|---|---|
| Địa chỉ | `href`, `normalUrl`, `hdUrl`, `oriUrl` |
| Bản xem trước | `thumb`, `thumbUrl` |
| Bản nét của ảnh | `params.hd`, `hdUrl`. Bong bóng hiện `href`, vì `thumb` quá nhỏ |
| Lời kèm ảnh | `title`, rồi `description`. Bỏ qua khi trùng tên tệp trong địa chỉ **[một nguồn]** |
| Tên tệp | `title`; thiếu đuôi thì thêm `params.fileExt` |
| Cỡ tệp | `params.fileSize`, `params.totalSize` (số hoặc chuỗi) |
| Rộng, cao | `params.width`, `params.height` |
| Thời lượng | `params.duration`, mili giây **[một nguồn]** |
| Âm thanh của tin thoại | `params.m4a`, rồi `href` |

Nhãn dán: `content` là `{"id": n, "catId": n, "type": n}`. Ảnh tĩnh ở
`https://zalo-api.zadn.vn/api/emoticon/sticker/webpc?eid={id}&size=130`. **[đối chiếu]**

### Nhóm ảnh

Ảnh gửi cùng lúc có chung `params.group_layout_id`, kèm `id_in_group` (từ 0) và `total_item_in_group`. **[đối chiếu]**

## Tải về

GET thẳng địa chỉ trong tin, chỉ khi là HTTPS tới tên miền tin cậy hoặc `dlfl.vn`, nơi giữ tệp người khác gửi
**[thật, 2026-12-27]**. Không gửi cookie. Chạy được với cả ảnh lẫn tệp. **[thật, 2026-12-27]**

## Tải lên

Dịch vụ `file`, dự phòng `https://tt-files-wpa.chat.zalo.me`. **[thật với tin riêng, 2026-12-27]** Hai bước.

**1. Từng mảnh 2 MB.** `POST` dạng multipart, trường `chunkContent` mang tên tệp; `params` mã hóa nằm trên query cùng
`type` = 2 (riêng) hoặc 11 (nhóm).

| | Riêng | Nhóm |
|---|---|---|
| Ảnh | `/api/message/photo_original/upload` | `/api/group/photo_original/upload` |
| Tệp, video | `/api/message/asyncfile/upload` | `/api/group/asyncfile/upload` |

`{"totalChunk", "fileName", "clientId", "totalSize", "imei", "isE2EE": 0, "jxl": 0, "chunkId": 1…, "toid" | "grid"}`

`clientId` giống nhau ở mọi mảnh. Phản hồi của mảnh cuối có `photoId, normalUrl, hdUrl, thumbUrl` (ảnh) hoặc `fileId`,
`clientFileId` (tệp).

**2. Gửi tin.**

- Ảnh: `…/photo_original/send` với `photoId, clientId (chuỗi), desc, width, height, rawUrl, hdUrl, thumbUrl, hdSize (chuỗi), imei,
  zsource: -1, ttl: 0, jcp: "{\"convertible\":\"jxl\"}"`; riêng thêm `toid, normalUrl`; nhóm thêm `grid, oriUrl`.
  Nhiều ảnh thì mỗi ảnh thêm `groupLayoutId, isGroupLayout: 1, idInGroup, totalItemInGroup, extMsgProp:
  "{\"groupMediaMsg\":{\"groupLayoutId\":…}}"`, và `desc` phải trống: lời kèm gửi thành tin chữ riêng.
- Tệp: `…/asyncfile/msg` với `fileId, checksum (MD5 hex), checksumSha: "", extention, fileExt, totalSize, fileSize (chuỗi), fileName,
  clientId, fType: 1, fileCount: 0, fdata: "{}", fileUrl, zsource: -1, ttl: 0`, cùng `toid` hoặc `grid`.

`fileUrl` của tệp đến sau, qua WebSocket: `data.controls[].content` có `act_type: "file_done"`, `fileId`, và
`data.url` (`data` là đối tượng hoặc chuỗi JSON). Có thể tới trước khi phản hồi tải lên về đến nơi. Chờ tối đa 30 giây.
**[đối chiếu]**

## Nhãn dán

Dịch vụ `sticker`, dự phòng `https://tt-sticker-wpa.chat.zalo.me`. Mọi yêu cầu là GET. **[một nguồn]**

| Điểm cuối `/api/message/sticker/…` | Thân | Kết quả |
|---|---|---|
| `category/list/v2` | chuỗi rỗng | `dataUrl`: địa chỉ một tệp JSON, có thể nén gzip, liệt kê mọi bộ: `id, name, iconUrl, totalImage` |
| `personalized/list` | chuỗi rỗng | `sticker_cates`: các bộ của tài khoản, là số hoặc `{cate_id}` |
| `category/sticker_detail` | `{"cid": "<id>"}` | mảng `id, cateId, type, stickerWebpUrl, stickerUrl` |
| `search` | `{"keyword", "imei"}` | mảng `cate_id, sticker_id, type` |

Gửi: `POST {chat}/api/message/sticker` hoặc `{group}/api/group/sticker` với `stickerId, cateId, type, clientId, imei, ttl: 0, zsource: -1`,
cùng `toid` hoặc `grid`. Thiếu `type` thì dùng 7. **[đối chiếu]**
