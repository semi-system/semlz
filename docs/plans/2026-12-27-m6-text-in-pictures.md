# Milestone 6: text inside pictures

**What it does.** Opening a picture over the window reads its text right away, without a button, unless that was switched off. Once that is done, the pointer becomes a text cursor above words; dragging marks them on the picture
itself, a double click marks a word, Ctrl+A all of them, and Ctrl+C or the menu of the right button copies. While it reads, and if there is no text, nothing is shown. Nothing leaves the computer.

## How

- `ocr` is a dynamic library with a plain interface for C (`crates/im-ocr/include/ocr.h`), made by `tools/build_ocr.sh` from Tesseract 5.5.6 and Leptonica 1.87.0 without anything that was not needed. It needs
  nothing but the system, has a folder of its own beside the program, and is only loaded when somebody opens a picture.
- `im-ocr` (layer 1) alone knows it: `Reader::read(grey, width, height, stop) -> Vec<Word { text, line, x, y, width, height }>`, places in parts of the picture, so that they hold at every zoom.
- `im-engine` reads one picture at a time on a thread of its own, which lets all others go first. Going to another one gives up. The reader is freed with the viewer. Words are never written to the disk or the log.
- `PictureText` keeps the words of the pictures of the open viewer and what is marked of them.

## What was measured

Eight sentences of a chat with names, numbers, addresses and prices, 97 words, in Segoe UI and Arial with 13 to 30 points of the screen, light and dark, compressed as JPEG with quality 82:

| | Right words | Slowest |
|---|---|---|
| **Vietnamese alone, as it is** | **97.9 %** | 0.19 s |
| Vietnamese alone, twice as large | 98.2 % | 0.23 s |
| Vietnamese and English together | 95.2 % | 0.24 s |

- An English text is read by the Vietnamese model with 97.6 % of its words right, so the English one (4 MB) stays out.
- A picture of 12 megapixels with 32 lines takes about a second, and half of its size 0.7 s with the same result. Larger ones than 3000 points on a side are therefore made smaller first.
- **As little as possible is used**, which the user asked for on 2026-12-27: one thread that lets all others go first, and tall pictures in strips of about 400 rows, cut where nothing is written. On the user's
  computer with Windows, a program that decodes and reads a picture takes at most:

| | Memory with the picture | Time |
|---|---|---|
| Screenshot of a window | 16 MB | 0.12 s |
| Screenshot of a phone, 1080 by 2340 | 17 MB | 0.38 s |
| Page full of text, 2250 by 3000 | 36 MB, as a whole about 76 | 2.2 s |

- Two threads would take half the time and 22 MB more. Wide pictures are not cut, because they often have columns, whose lines would get mixed up.
- Reading by itself can be switched off in the settings. A button on the picture does it then.
- Words of which it is less than 30 % sure are left out. That loses 3 right words of 1600; at 50 % it would be 21.
- The package grows by 6 MB, the download by 2.5 MB.

Photographs were not measured. If they matter and are read badly, PaddleOCR with ONNX Runtime (Apache 2.0, MIT) is the alternative.

**Not with** the recognition of the operating system: Windows only has the languages that are installed, which was English alone on the user's computer, and Linux has none.
