# Later

Wanted by the user, but only after every basic function is there (decided on 2026-12-27).

## Text inside pictures

**What it does.** Opening a picture over the window reads its text right away, without a button. Once that is done, the pointer becomes a text cursor above words; dragging marks them on the
picture itself, a double click marks a word, Ctrl+A all of them, and Ctrl+C or the menu of the right button copies. The official client works like this. While it reads, and if there is no text,
nothing is shown.

**How.** A crate `im-ocr` in layer 1, which alone knows the library, behind a thin layer of C like `im-codec`:

- `read(picture) -> Vec<Word { text, place, line, paragraph }>`, places in parts of the picture's size, so that they hold at every zoom.
- On a thread of its own, one picture at a time; going to another one gives up. Results are kept for the pictures of the open viewer, never on disk or in the log.
- The model is loaded with the first picture and freed with the viewer.

**With what.** Tesseract 5.5.6 (Apache 2.0) with Leptonica 1.87.0 (a BSD licence with two clauses), built as small as possible: without the old engine, tools, OpenMP, curl and libarchive. Pictures come from `im-media`
as pixels, so Leptonica needs none of its picture libraries. Data from `tessdata_fast` 4.1.0: Vietnamese 0.5 MB, English 4.1 MB. Debian's libraries take 6 MB, so the package would grow by about 11 MB at most.

| File | SHA-256 |
|---|---|
| `leptonica-1.87.0.tar.gz` (release) | `c73363397f96eb1295602bf44d708a994ad42046c791bf03ea0505d829bdb6a7`, the same as GitHub states |
| `tesseract` archive of tag 5.5.6 | `0344a7f4dee60cb59aa3898537db71e704657e7ed5d1ab3d4abf21f15c8a6cdd`, as downloaded |
| `vie.traineddata` | `79df64caf7bcfb2a27df5042ecb6121e196eada34da774956995747636d5bfa1`, as downloaded |
| `eng.traineddata` | `7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2`, as downloaded |

**Measure first.** Nothing has been measured yet: how well it reads screenshots of chats, light and dark, in Vietnamese; how long a picture of 12 megapixels takes; whether the Vietnamese model reads
English well enough to leave the other one out; and what it adds to the package. If photographs matter and are read badly, PaddleOCR with ONNX Runtime (Apache 2.0, MIT) is the alternative.

**Not with** the recognition of the operating system: Windows only has the languages that are installed, which was English alone on the user's computer, and Linux has none.

## Others

- A choice to show a map inside place messages, off by default, because the map service learns the place.
- Pictures of the screen on Wayland, through the desktop's portal.

## Reporting someone

The official card of a person also offers to report them. It would be `POST /api/report/abuse-v2`, which cannot be tried without accusing somebody.

## Smaller things that were tried

- When someone was last online: `GET /api/social/profile/lastOnline {uid, conv_type: 1, imei}` answers, but said 0 for everyone asked (2026-12-27), so what a real time looks like is unknown.
  `/api/social/friend/onlines` is gone (404).
- Where the account is signed in: `GET /api/devices/linked {imei}` of the service `aext` only gives a sealed identity and an empty list of companions, nothing that could be shown.
- Prepared texts with a picture are left out of the list, because only words can be put into what is being written.
