# Performance measurements

## Milestone 3

Measured on 2026-12-27 as below, five runs each, 60 Hz display: work per frame p50 1.4 to 1.6 ms, p95 3.1 to 4.1 ms, late frames 0 (one run of 1.1 %), memory 110 to 115 MB in use and 58 to 64 MB in
the tray, changing the conversation 19 to 21 ms. The package has 70 MB unpacked.

Two things were tried and undone, because the differences were smaller than those between runs of one build:

- Rows that only make their day, picture, foot and kinds of cards when they need them: p95 2.0 to 4.1 ms, memory the same. Work per frame is not in these parts.
- Loading Qt's dialogs for files only with the first one: 59 to 63 MB in the tray.

## Milestone 2, near its end

Measured on 2026-12-27 on the same Windows computer, on its 60 Hz display, five runs of the new build and three of one from the morning, before voice messages, videos and languages.

| Figure | Budget | New | Morning |
|---|---|---|---|
| Frames per second while scrolling | that of the display | 59.7 | 59.7 |
| Late frames | 1 % | 0 | 0 |
| Work per frame, p50 | | 1.2 to 1.9 | 1.2 to 1.3 |
| Work per frame, p95 | 4 ms | **4.1 to 5.3** | **1.7 to 5.1** |
| Memory in use | 150 MB | 112 | 100 |
| Memory in the tray | 60 MB | 60 to 64 | 50 to 53 |
| Changing the conversation, p95 | 100 ms | 18 to 25 | 17 to 22 |

Windows package: 69 MB unpacked.

- **Work per frame goes over its budget.** The runs of one build differ as much as the builds do, so the newer functions are not shown to be the reason. The costly frames are those in which rows
  of messages are made, and at 60 Hz twice as many come into view with each frame as at 120 Hz. To be made cheaper: a row consists of too many parts that most messages do not need.
- Memory grew by about 10 MB, in the tray to the edge of its budget.

## Milestone 1, with the sign-in and message screens

Measured on 2026-12-26 on the same Windows computer as milestone 0, median of three runs, 120 Hz display. A game was running at the time, so
"late frames" is noisy.

| Figure | Budget | Result |
|---|---|---|
| Frames per second while scrolling | that of the display | 119.7 |
| Late frames | 1 % | 1.1 (three runs: 0.3 / 1.7 / 1.1) |
| Work per frame, p95 | 4 ms | 1.5 |
| Memory in use | 150 MB | 94 |
| Memory in the tray | 60 MB | 46 |
| Start until the list is seen | 1,000 ms | 341 |
| Changing the conversation, p95 | 100 ms | 10 |
| One more account in the background, 1,000 conversations (Linux) | 10 MB | 3.2 |

Windows package: 59 MB unpacked.

Memory is lower than in milestone 0 because **the old measurement reported too much**: it ran within a single event, so that Qt had no chance to
destroy the rows of the conversation before, about 0.65 MB per change. After changing the conversation 800 times in a row memory stays at 93 MB.

# Baseline, milestone 0

The figures for memory and work per frame in this part are too high, for the reason above.

Measured on 2026-12-26, release build, sample data of 1,000 conversations × 10,000 messages, window of 1100×740. Nothing was called to force memory
to be released before measuring.

## Windows 10, a real computer

Intel i7-10700, Radeon RX 5700 XT, Direct3D 11, two 1920×1080 displays: the main one at 60 Hz, the second at 120 Hz. The 120 Hz column is the median
of three runs, the 60 Hz column a single run. Memory is Private Bytes.

| Figure | Budget | 120 Hz | 60 Hz |
|---|---|---|---|
| Frames per second while scrolling | that of the display | 119.7 | 59.7 |
| Late frames | 1 % | 0 | 0 |
| Work per frame, p95 | 4 ms | 2.2 | 1.6 |
| Work per frame, p99 | 8.3 ms | 3.1 | 2.3 |
| Memory in use | 150 MB | 126 | 124 |
| Memory in the tray | 60 MB | 58 | 59 |
| Start until the list is seen | 1,000 ms | 260 | 206 |
| Changing the conversation, p95 | 100 ms | 12 | 17 |

Package: 48 MB unpacked (Qt 45 MB, the application 0.5 MB), 13 MB compressed with xz.

### Following the display's rate

With Qt's defaults, a window on the 120 Hz display only reaches 60 frames per second while the main display runs at 60 Hz: the wait when presenting a
frame follows the main one. `app/platform/FramePacing.cpp` leaves that wait out and takes the rhythm from the display the window is on.
Since Qt 6.12 the rhythm is only given to windows with a swap interval, which would bring that wait back, so ours are handed to Qt for it. Without
that they drew 180 frames per second on a 60 Hz display. `late_frames_percent` and `surplus_frames_percent` in the budget keep both from coming back.

With `--data`, the measured window follows the choices in the `interface.ini` of that folder, such as `frameRate`.

## Linux (WSL2)

Median of three runs, Qt 6.10.2, Mesa 26.0.8. Memory is PSS. WSL limits windows to 60 Hz.

| Figure | Budget | Drawn by the CPU | OpenGL (llvmpipe) |
|---|---|---|---|
| Memory in use | 150 MB | 97 | **238** |
| Memory in the tray | 60 MB | **87** | **215** |

Bold figures are over budget. In WSL, OpenGL brings along Mesa's software renderer (about 140 MB), so this says little about a real Linux computer. In
the tray only 10 MB of the heap are used; about 30 MB are free but kept by glibc because of fragmentation. To be measured again on Linux with a GPU.

## macOS

Not verified yet.

## Measuring again

    python3 bench/measure.py --binary ~/build/semlz/cmake/release/semlz --out /tmp/result.json

On Windows: `Semlz.exe --demo 1000,10000 --screen 1 --bench result.json`. `--screen` chooses the display; the window that is measured does not take the
keyboard from other applications.
