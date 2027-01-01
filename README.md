# Semlz

[Tiếng Việt](README.vi.md) · [Website](https://semlz.hainth.edu.vn/en/) · [Benchmark](https://semlz.hainth.edu.vn/en/benchmark/) · [Download](https://github.com/semi-system/semlz/releases/latest)

A messenger for Windows and Linux that works with Zalo accounts. It can be built for macOS too, but is neither tested nor packaged there for now. The core is written in Rust, the interface in C++ and Qt 6.

**Unofficial.** Semlz is not affiliated with or endorsed by VNG or Zalo. It talks to a service that does not publish its protocol: it may stop working at any
time, and accounts that use it may be restricted. Try it with a spare account first.

![The window of Semlz with made-up conversations](website/images/chat-light.webp)

The project is under development. Versions are on the [page with the releases](https://github.com/semi-system/semlz/releases).

## What works

- Signing in with a QR code or a phone number, with several accounts at once
- Conversations and groups: text, pictures, files, parts of the screen with drawings on them, stickers, replies, mentions, reactions, recalling
- Voice messages: recording, listening, and turning them into text; videos and GIFs inside the application; finding GIFs
- What is behind a link, before it is sent: Zalo visits the page, not your computer
- Translating messages; choosing several of them to copy, pass on, recall or delete; marking a part of one to copy, translate or pass on
- Passing messages on; contact cards, places and bank accounts; making reminders; sending a text later
- An interface in English or Vietnamese, or in a language of your own
- Received, seen and typing, in groups with who has seen; what others learn can be switched off
- Looking at PDFs, copying what is written in them or saving it as a text file; a program of its own reads them, with as few rights as the system allows
- Marking and copying the text in pictures, which are read on this computer: by a button, or by themselves
- Seeing what a recalled message said, if it had reached this computer
- Friends and groups: finding, asking, approving, roles, blocking, invitations, settings and links; polls and notes; files and links of a group from before this computer knew it
- Older messages from the phone, after someone agrees there; the history in one file that opens with a password; messages back to the phone; everything straight to another computer in the same network
- Search that ignores accents; labels, two boxes, pinned and silenced conversations; messages pinned for everyone
- Calls with one person, with sound and video, which stand in the conversation afterwards; showing the screen in them (not on Wayland); putting one on hold; several calls ringing at once; keeping a call in a file
- Calls in groups, with sound and video, and asking further people in
- Staying in the system tray; light and dark

Calls in groups, putting a call on hold and moving to another computer are new and have not been tried on the real service yet. End-to-end encrypted conversations
between two people (texts, answers, pictures, files, recordings, contact cards) are there, but switched off, for the same reason.

## Privacy

Messages, pictures and sessions stay on your computer and are encrypted; the keys are in the system's key store. Semlz has no servers of its own, collects nothing
and only connects to the servers of the service, and once a day to GitHub to look for a new version, which can be switched off. At its first start it fetches
OpenH264 from Cisco, which makes your picture in calls; that can be switched off as well. The log holds no messages, names or user ids,
takes 2 MB at most and forgets everything after two weeks, unless you choose otherwise.

To keep all of this on another drive, install Semlz there and make a folder `data` beside the program. What was kept before is found again once
it is moved into it, while Semlz is not running. The keys stay in the key store of the system, so it opens on this computer alone.

[PRIVACY.md](PRIVACY.md) tells it in full.

## Building

On Ubuntu, or WSL:

```bash
bash tools/setup-wsl.sh            # tools and Qt 6.10
cmake --preset dev && cmake --build --preset dev
ctest --preset dev
bash tools/check.sh                # every check
```

For Windows from Linux: `bash tools/setup-windows-cross.sh`, then `cmake --preset windows`. CI builds and tests on all three systems, see
[build.yml](.github/workflows/build.yml).

## Finding your way

| Where | What |
|---|---|
| [crates](crates) | The core, one library for each task; lower layers know nothing of higher ones |
| [app](app) | The interface |
| [docs/languages.md](docs/languages.md) | How to translate the interface or change its words, with a JSON file |
| [contract](contract/README.md) | Samples of every request, answer and frame exchanged with the service, with everything personal replaced |
| [docs/protocol](docs/protocol/README.md) | The protocol explained |
| [docs/specs](docs/specs), [docs/plans](docs/plans) | Design and plans |

## Licence

[Apache 2.0](LICENSE). Qt is used under the LGPL 3.0 and FFmpeg under the LGPL 2.1. "Zalo" is a trademark of its owner and is only mentioned to describe
compatibility.
