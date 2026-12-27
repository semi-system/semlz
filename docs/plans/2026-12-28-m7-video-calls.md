# Milestone 7: pictures in calls with one person

The other side can be seen, also in a call from a real phone (2026-12-28). Our own picture is sent as well, which only a stand-in for the relay has seen.

## What is known

From the notes of other projects, not tried by us:

- Both sides agree on pictures with `callType` 1 while the call is made.
- H.264 at about 640 by 480, with 90 kHz in RTP. Whole pictures have payload type 98, those that only say what changed 97. Some phones send HEVC instead.
- A picture of more than 1140 bytes is cut up. Each piece begins with two bytes: `1C 80` the first, `1C 00` those between, `1C 40` the last.
- `0D`, `0E` and `0F` stand before the packets where sound has `03`, `04` and `05`.

## What it takes

| Part | With what |
|---|---|
| Showing the other side | FFmpeg, which is here already. We say that we cannot read HEVC |
| The camera | FFmpeg as well (`dshow`, `avfoundation`, `v4l2`) |
| Sending our own picture | An encoder for H.264. FFmpeg has none of its own under the LGPL |

A trial build for Windows with HEVC, the camera and the encoder of the system is about 1 MB larger than ours, and stays under the LGPL.

## The encoder

Measured on Windows 10 with FFmpeg 8.1.4 and made-up pictures of 640 by 480, 30 a second (2026-12-28):

| | First packet comes with | Of our time for each picture |
|---|---|---|
| Media Foundation, on the graphics card (AMD) | the first picture | 6 ms |
| Media Foundation, without it | the 17th picture, half a second late | 0.25 ms |

The delay without a graphics card stayed the same with every setting FFmpeg offers, and is too long for a conversation. Linux has nothing at all without a graphics card.

**Decided by the user on 2026-12-28:** OpenH264 in the file that Cisco has built. Cisco pays the licence for the patents on H.264 only for that, and only if it reaches the computer of the person by itself. So it is never
part of a package: the application fetches it without being asked to when the camera is switched on for the first time, and checks it. The settings can switch it off, and show the words and the terms that Cisco asks for.
The pipeline fetches the same files for the tests and notices when they change. The encoders of graphics cards can come later, to save power.

## Tasks

- [x] **1. Packets** (`im-call/src/picture.rs`): cutting up and putting together, with pieces that come late, twice or never. Tested with a bad network and with anything a stranger may send.
- [x] **2. Seeing the other side** (`im-codec/src/sight.rs`, `im-engine/src/sight.rs`, `CallPicture`, `CallWindow.qml`): decoding without a delay on a thread of its own, asking for what is lost, and a window that
  takes the form of the picture.
- [x] **3. The encoder and the camera** (`im-codec/src/coder.rs`, `camera.rs`, `im-update/src/cisco.rs`). `crates/im-codec/examples/cameras.rs` tries a real camera, which nobody has done yet.
- [x] **4. Showing ourselves** (`im-engine/src/studio.rs`, `calls.rs`): on and off during a call, less of it over a bad way, and a call that goes on without a camera.
- [x] **5. The interface:** ourselves small beside the other side, calling with video, picking up with or without the camera, and the settings that Cisco asks for. Choosing among several cameras is left: the first
  that can be opened is taken.
- [x] **Keeping a call in a file** (`im-codec/src/tape.rs`, `im-engine/src/tape.rs`), asked for by the user on 2026-12-28: both voices, and what is seen by both. The other side is not told, and the interface says so once.
- [ ] **6.** Together with the user.
