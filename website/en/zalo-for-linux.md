---
title: "Zalo on Linux: Ubuntu, Debian, Mint, Fedora, Arch"
description: "Zalo has no official Linux version. How to install Semlz, an unofficial client for your Zalo account, on Ubuntu, Debian, Mint, Fedora and Arch."
permalink: /en/zalo-for-linux/
other: /zalo-cho-linux/
date: 2026-12-29T21:00:00+07:00
last_modified_at: 2026-12-29
---

[← Semlz](index.md)

**Zalo has no official application for Linux** (as of December 2026). There are two ways: [Zalo Web](https://chat.zalo.me) in a browser, or an
unofficial client such as **Semlz**, which runs on Linux itself and needs neither Wine nor a browser.

> Semlz is **unofficial**. Zalo's terms (clause 4.7) do not allow signing in with other software, so an account may be restricted. Try it with
> a spare account first. If you have to be sure, use Zalo Web.

![The window of Semlz with the list of conversations and one of them](../images/chat-dark.webp){: width="1100" height="740"}

## Ubuntu, Debian, Linux Mint
{: #deb}

Get the `.deb` from the [page with the releases](https://github.com/semi-system/semlz/releases/latest), open a terminal in the folder with it, and run:

```bash
sudo apt install ./semlz_*_amd64.deb
```

Then open **Semlz** from the list of applications. `sudo apt remove semlz` removes it.

## Fedora, Arch and others
{: #archive}

Get `linux-x86_64.tar.gz`, unpack it and run it. Nothing has to be installed:

```bash
tar xzf Semlz-*-linux-x86_64.tar.gz
./Semlz/semlz
```

## Which systems
{: #systems}

- Computers with a **64-bit Intel or AMD** processor (x86_64). There is no version for ARM yet.
- Before each release, Semlz is started automatically on **Ubuntu 22.04, Debian 12, and the latest Fedora and Arch Linux**.
- Its own libraries come with the package, so those of the system are left alone.

## Good to know on Linux
{: #notes}

- **Sharing the screen in calls** works on X11, and not on Wayland yet.
- **GNOME** has no system tray by itself (Ubuntu adds one). Without the AppIndicator extension, closing the window ends Semlz, and nothing is received any more.
- **The keys** are in the key store of the system, such as GNOME Keyring or KWallet. Without one they are in a file that only you can read, and the
  settings say so.
- **Updates:** Semlz tells when there is a new version. Get it and install it over the old one. Your messages stay.
- **The data** is in `~/.local/share/semlz`.
- Performance has only been [measured on Windows](benchmark.md), not on Linux yet.
