---
title: "Questions about Semlz: safety, accounts, Zalo PC"
description: "Can using Semlz get a Zalo account restricted, where are messages kept, how does it differ from Zalo PC, is it free, and how is it removed."
permalink: /en/faq/
other: /hoi-dap/
date: 2026-12-29T21:00:00+07:00
last_modified_at: 2026-12-29
faq:
  - q: "Is Semlz made by Zalo?"
    a: "No. Semlz is made by semi-system, and neither affiliated with nor endorsed by VNG or Zalo."
  - q: "Can my account be restricted for using Semlz?"
    a: "It can. Zalo's terms (clause 4.7) do not allow signing in with software that was not approved. Nobody can promise anything, so try it with a spare account first."
  - q: "Is Semlz free?"
    a: "Yes. It costs nothing, shows no advertisements, and is open source under the Apache-2.0 licence."
  - q: "Where are my messages kept?"
    a: "On your computer, encrypted. Semlz has no servers of its own and collects nothing. Messages still go through the servers of Zalo, as with the official application. See the page about [privacy](/en/privacy/)."
  - q: "How does Semlz differ from Zalo PC?"
    a: "Semlz is lighter, uses several accounts at once, and runs on Linux. Zalo PC is the official application and does more. The figures are on the page with the [benchmark](/en/benchmark/)."
  - q: "Can I use Semlz and Zalo PC side by side?"
    a: "Not with the same account: signing in to Semlz signs it out of Zalo PC. Zalo on the phone goes on as before."
  - q: "Why does Windows warn me when I install it?"
    a: "Semlz is signed with a certificate of its own and not with a bought one, so Windows does not know the publisher. Only get it from the releases on GitHub, then choose More info and Run anyway."
  - q: "Can I get my older messages?"
    a: "Yes, if the phone still has them. Ask for them in Semlz and agree on the phone. Messages can also be moved from one computer with Semlz to another in the same network."
  - q: "How do I remove Semlz?"
    a: "On Windows like any other application, and it asks whether to delete the data as well. On Ubuntu or Debian, run sudo apt remove semlz. Messages on the phone are not touched."
---

[← Semlz](index.md)

Semlz is an **unofficial** application that works with Zalo accounts on Windows and Linux. These questions come up most.

{% for item in page.faq %}
## {{ item.q }}

{{ item.a }}
{% endfor %}
