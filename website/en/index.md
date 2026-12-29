---
title: "Semlz: an unofficial Zalo client for Windows and Linux"
description: "Free, open-source messenger that works with your Zalo account on Windows and Linux. Several accounts at once, messages kept on your own computer."
home: true
other: /
seo: { type: WebSite }
date: 2026-12-29T18:00:00+07:00
last_modified_at: 2026-12-29
---

**Semlz** is a messenger for the desktop that works with the **Zalo account** you have. Its core is written in Rust and its interface in
C++ and Qt 6; there is no browser inside. Free and open source (Apache-2.0), for Windows 10, Windows 11 and Linux.

> **Read this first.** Semlz is **unofficial**. Zalo's terms (clause 4.7) do not allow signing in with other software, so an account that
> uses Semlz may be restricted, and the application may stop working whenever Zalo changes something. Try it with a spare account first.

![The window of Semlz with the list of conversations and one of them, light](../images/chat-light.webp){: width="1100" height="740"}

## Guides

- [Zalo on Linux](zalo-for-linux.md): installing it on Ubuntu, Debian, Mint, Fedora, Arch.
- [Several accounts at once](multiple-accounts.md): adding a second one, and using them day by day.
- [Benchmark](benchmark.md): memory, CPU and start beside Zalo PC.
- [Questions](faq.md): restricted accounts, how it differs from Zalo PC, how to remove it.
- [Privacy](privacy.md): what Semlz does with your data.

## What it does

- **Several accounts at once**: all of them receive messages and calls, and you change between them without signing out.
- **It runs on Linux**: a `.deb` for Ubuntu, Debian and Mint, and an archive for other systems.
- **Messages in full**: pictures, videos, files, stickers, voice messages, replies, mentions, reactions, recalling, polls, notes.
- **Voice and video calls**, sharing the screen (not on Wayland), and recording a call. Calls in groups and putting a call on hold are new and little tried.
- **Reads the text in pictures** on your computer, without sending them anywhere. Translates messages when you ask for it.
- **Shows PDFs** in the application, with their text to copy or save.
- **Reads unseen**: choose not to tell others that you have read or are typing, and still see it of them.

![The window of Semlz, dark](../images/chat-dark.webp){: width="1100" height="740"}

## How light it is

On the same computer, Semlz uses **{% include n.html v=site.data.bench.outside.semlz.figures.open.private_working_set_mb.median d=0 %} MB of memory** and Zalo PC
**{% include n.html v=site.data.bench.outside.zalo.figures.open.private_working_set_mb.median d=0 %} MB**. How that was measured, what it does not say, and the raw figures are on the page with the [benchmark](benchmark.md).

## Where your messages are

Messages, pictures and the session are kept and encrypted **on your computer**. Semlz has no servers of its own and collects nothing. See
the page about [privacy](privacy.md).

## Installing

- **Windows 10, 11**: get `setup.exe` from the [page with the releases](https://github.com/semi-system/semlz/releases/latest). Windows warns
  about an unknown publisher, because the application is signed with a certificate of its own: **More info**, then **Run anyway**.
- **Ubuntu, Debian, Mint**: get the `.deb`, then `sudo apt install ./semlz_*.deb`.
- **Other Linux systems**: get the `.tar.gz`, unpack it and run `Semlz/semlz`.

Then scan the QR code with Zalo on your phone, or sign in with your phone number.
