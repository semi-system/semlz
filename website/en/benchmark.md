---
title: "Semlz and Zalo PC measured: memory, CPU and start"
description: "Real figures on Windows 10: memory, CPU, start and installed size of Semlz 27.1.1 and Zalo PC 26.12.20, with the method and the raw data."
permalink: /en/benchmark/
other: /do-hieu-nang/
date: 2026-12-29T20:00:00+07:00
last_modified_at: 2026-12-29
---
{% assign s = site.data.bench.outside.semlz %}{% assign z = site.data.bench.outside.zalo %}{% assign so = s.figures.open %}{% assign zo = z.figures.open %}{% assign a = site.data.bench.inside.hz60.figures %}{% assign b = site.data.bench.inside.hz120.figures %}

[← Semlz](index.md)

On the same Windows 10 computer, with its window open and left alone, **Semlz uses {% include n.html v=so.private_working_set_mb.median d=0 %} MB of memory in 1 process**, and **Zalo PC uses
{% include n.html v=zo.private_working_set_mb.median d=0 %} MB in {% include n.html v=zo.processes.median d=0 %} processes**. Measured on 29 December 2026, three rounds each.

> Semlz is **unofficial** and **does less** than Zalo PC, which is one reason why it needs less. Please read
> [what these figures do not say](#limits) before comparing.

## Semlz and Zalo PC
{: #compare}

| | Semlz {{ s.version }} | Zalo PC {{ z.version }} |
|---|---|---|
| Memory in use, as in Task Manager | {% include n.html v=so.private_working_set_mb.median d=0 %} MB <small>({% include n.html v=so.private_working_set_mb.lowest d=0 %} – {% include n.html v=so.private_working_set_mb.highest d=0 %})</small> | {% include n.html v=zo.private_working_set_mb.median d=0 %} MB <small>({% include n.html v=zo.private_working_set_mb.lowest d=0 %} – {% include n.html v=zo.private_working_set_mb.highest d=0 %})</small> |
| Memory asked for | {% include n.html v=so.private_mb.median d=0 %} MB <small>({% include n.html v=so.private_mb.lowest d=0 %} – {% include n.html v=so.private_mb.highest d=0 %})</small> | {% include n.html v=zo.private_mb.median d=0 %} MB <small>({% include n.html v=zo.private_mb.lowest d=0 %} – {% include n.html v=zo.private_mb.highest d=0 %})</small> |
| Memory in use while minimized | {% include n.html v=s.figures.minimized.private_working_set_mb.median d=0 %} MB <small>({% include n.html v=s.figures.minimized.private_working_set_mb.lowest d=0 %} – {% include n.html v=s.figures.minimized.private_working_set_mb.highest d=0 %})</small> | {% include n.html v=z.figures.minimized.private_working_set_mb.median d=0 %} MB <small>({% include n.html v=z.figures.minimized.private_working_set_mb.lowest d=0 %} – {% include n.html v=z.figures.minimized.private_working_set_mb.highest d=0 %})</small> |
| Memory of the graphics card | {% include n.html v=so.graphics_mb.median d=0 %} MB <small>({% include n.html v=so.graphics_mb.lowest d=0 %} – {% include n.html v=so.graphics_mb.highest d=0 %})</small> | {% include n.html v=zo.graphics_mb.median d=0 %} MB <small>({% include n.html v=zo.graphics_mb.lowest d=0 %} – {% include n.html v=zo.graphics_mb.highest d=0 %})</small> |
| Processes | {% include n.html v=so.processes.median d=0 %} | {% include n.html v=zo.processes.median d=0 %} |
| CPU while left alone, of one core | {% include n.html v=so.cpu_percent_of_a_core.median d=2 %}% <small>({% include n.html v=so.cpu_percent_of_a_core.lowest d=2 %} – {% include n.html v=so.cpu_percent_of_a_core.highest d=2 %})</small> | {% include n.html v=zo.cpu_percent_of_a_core.median d=2 %}% <small>({% include n.html v=zo.cpu_percent_of_a_core.lowest d=2 %} – {% include n.html v=zo.cpu_percent_of_a_core.highest d=2 %})</small> |
| From the start to a window | {% include n.html v=s.figures.window_ms.median d=0 %} ms <small>({% include n.html v=s.figures.window_ms.lowest d=0 %} – {% include n.html v=s.figures.window_ms.highest d=0 %})</small> | {% include n.html v=z.figures.window_ms.median d=0 %} ms <small>({% include n.html v=z.figures.window_ms.lowest d=0 %} – {% include n.html v=z.figures.window_ms.highest d=0 %})</small> |
| Installed size | {{ s.installed_mb }} MB | {{ z.installed_mb }} MB |

The first figure is the median of three rounds, those in brackets are the lowest and the highest.

## Semlz by itself
{: #semlz}

Semlz measures itself with made-up data: 1,000 conversations of 10,000 messages. The median of five runs on each display.

| | 60 Hz | 120 Hz |
|---|---|---|
| Frames per second while scrolling | {% include n.html v=a.animation_fps.median d=1 %} | {% include n.html v=b.animation_fps.median d=1 %} |
| Late frames | {% include n.html v=a.late_frames_percent.median d=1 %}% | {% include n.html v=b.late_frames_percent.median d=1 %}% |
| Work for one frame, 95% of them | {% include n.html v=a.frame_work_p95_ms.median d=1 %} ms | {% include n.html v=b.frame_work_p95_ms.median d=1 %} ms |
| Changing the conversation, 95% of the time | {% include n.html v=a.switch_p95_ms.median d=0 %} ms | {% include n.html v=b.switch_p95_ms.median d=0 %} ms |
| From the start until the list is seen | {% include n.html v=a.startup_ms.median d=0 %} ms | {% include n.html v=b.startup_ms.median d=0 %} ms |
| Memory asked for, window open | {% include n.html v=a.private_mb_active.median d=0 %} MB | {% include n.html v=b.private_mb_active.median d=0 %} MB |
| Memory asked for, in the tray | {% include n.html v=a.private_mb_hidden.median d=0 %} MB | {% include n.html v=b.private_mb_hidden.median d=0 %} MB |

**Two of these miss Semlz's own goals:** memory in the tray is to stay below 60 MB, and the work for one frame below 4 ms.

## How it was measured
{: #method}

- **Computer:** Intel Core i7-10700, 32 GB of memory, Radeon RX 5700 XT, NVMe disk, Windows 10 build 19044, two displays of 1920 x 1080 at 60 and 120 Hz.
- **Order:** in turns, with only one of the two running. Start, set the window to 1100 x 740, leave it alone for five minutes, measure for one, minimize, measure again.
- **Source:** all processes of a program together, with what Windows tells about any program. Nothing of Zalo's files, messages or connections is read.
- **"In use"** is private memory that is in RAM, the figure that Task Manager shows. **"Asked for"** includes what has not been used.

You can measure again with the [script](https://github.com/semi-system/semlz/blob/main/bench/outside.ps1), and look at
[all raw figures](https://github.com/semi-system/semlz/blob/main/website/_data/bench.json).

## What these figures do not say
{: #limits}

- One computer, and only Windows. **Linux has not been measured.**
- Zalo PC does more, and a program that does more usually needs more.
- The accounts differ: Semlz had two signed in, Zalo PC one.
- A few other programs ran in the background. One round of Semlz was much higher than the other two, and is kept in the table.
- "A window" does not mean that the messages are there already, with either of them.
- Calls, videos and many hours of use have not been measured.
