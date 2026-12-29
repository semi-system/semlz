---
title: "What Semlz does with your data"
description: "Semlz has no servers of its own and collects nothing. What it connects to, what it keeps on your computer, and what others learn about you."
permalink: /en/privacy/
other: /rieng-tu/
date: 2026-12-29T21:00:00+07:00
last_modified_at: 2026-12-29
---

[← Semlz](index.md)

**Semlz has no servers of its own. It collects nothing, counts nothing and shows no advertisements.** Nobody who works on it can see anything of yours. This is a
summary; all of it is in [PRIVACY.md](https://github.com/semi-system/semlz/blob/main/PRIVACY.md).

Semlz is **unofficial**. Messages still go through the servers of Zalo, whose terms hold for that.

## What it connects to
{: #connections}

| Where | When | What it learns |
|---|---|---|
| The servers of Zalo | While you are signed in | The same as from the official application: your messages, calls, and what you do in it |
| GitHub | Once a day, and when you look for a new version | That a computer with your internet address asks for the newest version. Can be switched off under **About** |
| Cisco | Once, at the first start | That a computer with your internet address fetches OpenH264, for your picture in calls. Can be switched off under **Calls** |

## What stays on your computer
{: #kept}

- **Messages, pictures and sessions** are encrypted. The keys are in the key store of the system. Where there is none they are in a file, and the settings say so.
- **The log** holds no messages, names, phone numbers or user ids, and is never sent anywhere by itself.
- **Files that you save and calls that you record** are ordinary files and not encrypted. The other side is not told of a recording; in many countries you have to ask first.
- **The text in pictures and PDFs** is read on your computer and sent nowhere.

## When Zalo learns more
{: #zalo}

- **Translating a message** and **turning a voice message into text** are done by Zalo, and only when you ask for it.
- **Links that you write** are told to Zalo for their preview, also before you send them. Can be switched off under **Messages**.
- **Stickers that fit** are found by comparing words on your computer. Only if the whole text is on the list, such as "hello", Zalo learns that word. Can be switched off under
  **Messages**.

## What others learn
{: #others}

- You choose whether others are told that you have read or are typing. You still see it of them.
- Semlz can show a recalled message again if it had reached this computer. Others can do the same with yours.

## Deleting it
{: #delete}

Signing out can delete everything of an account on this computer. Removing the application on Windows asks whether to delete all of it. Neither changes anything on your phone or at
Zalo.
