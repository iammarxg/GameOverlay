<div align="center">

<img src="docs/img/logo.svg" width="72" alt="">

# GameOverlay

**A light performance overlay for PC games**

Shows how your game is running, with and without frame generation, and saves what happened so you can find out why it stuttered.

[![Checks](https://github.com/iammarxg/GameOverlay/actions/workflows/checks.yml/badge.svg)](https://github.com/iammarxg/GameOverlay/actions/workflows/checks.yml)
[![Release](https://img.shields.io/github/v/release/iammarxg/GameOverlay?include_prereleases&label=release&color=10262C)](https://github.com/iammarxg/GameOverlay/releases)
[![Downloads](https://img.shields.io/github/downloads/iammarxg/GameOverlay/total?color=10262C)](https://github.com/iammarxg/GameOverlay/releases)
[![License](https://img.shields.io/github/license/iammarxg/GameOverlay?color=10262C)](LICENSE)
[![Last commit](https://img.shields.io/github/last-commit/iammarxg/GameOverlay?color=10262C)](https://github.com/iammarxg/GameOverlay/commits/main)
![Status](https://img.shields.io/badge/status-first%20beta-FFB27A)
![Windows first](https://img.shields.io/badge/platform-Windows%20first-10262C)
![Rust](https://img.shields.io/badge/built%20with-Rust-10262C)

<img src="docs/img/mockup.png" alt="Mockup of the overlay in the corner of a game: frame rate with rendered frames, a frame time graph, what is limiting the frame rate, GPU and CPU." width="712">

<sub>A mockup with made-up numbers. Download <a href="docs/mockup.html">docs/mockup.html</a> and open it in a browser to move the widgets around.</sub>

</div>

## Status

First beta for Windows 10 and 11, 64-bit. "GameOverlay" is a working title until it has a real name.
Betas are built by hand and posted under [Releases](https://github.com/iammarxg/GameOverlay/releases).

| Works now | Not yet |
|---|---|
| FPS, 1% and 0.1% lows, frame time graph, latency, what limits the frame rate | Recordings and JSON export |
| GPU, CPU, VRAM, memory, battery, clock | Installer |
| Nine layouts, from a vertical column to a thin bar, and your own | Exclusive fullscreen in old games |
| A setting for each game: on or off, layout, position | Second screens, phones, USB displays |
| Separate cards or one joined panel, nine colour sets | Linux, handhelds, macOS |

Tested on one PC so far, with an NVIDIA card. The AMD and Intel parts follow the makers' documentation and still need someone to try them.

## Using it

1. Start `GameOverlay.exe`. The settings window opens and an icon appears next to the clock.
2. Start a game. The overlay shows up by itself.
3. **Ctrl + Shift + O** hides or shows it. In a program it didn't take for a game, the same keys add it.
   **Ctrl + Shift + L** switches to the next layout.

Settings are kept in `%LOCALAPPDATA%\GameOverlay`. For a portable copy, make a folder called `GameOverlay data` next to the exe.

## What it does to your games

It loads nothing into a game. Frames come from [PresentMon](https://github.com/GameTechDev/PresentMon), which listens to what Windows reports.
Every reading was measured on its own, against doing nothing, with `examples/cost.rs`, on one PC with an RTX 5070 Ti:

- No sensor changed frame times by a measurable amount: all within 0.06 ms at 4.2 ms a frame.
- PresentMon can also follow the graphics card's work. Switching that on froze the test game for 20 to 44 ms every time, so this app never does.
- Reading frames added at most 0.02 ms a frame, at about 1,000 FPS.
- Not measured yet: the driver part, AMD and Intel cards, and whether the overlay window changes latency or variable refresh rate in fullscreen games.

## Sensors

Everything is built in. GPU readings come from the graphics driver or Windows. CPU temperature and the hotspot of RTX 50 cards can only be read through
a driver, so they are off until you turn them on in settings. That uses the signed [PawnIO](https://pawnio.eu) driver, which comes with the app.

## Building

Needs [Rust](https://rustup.rs) on Windows: `cargo build --release`. Tests: `cargo test`.

[The plan](docs/plan.md) says where this is going.

## License

[MIT](LICENSE). Included parts keep their own: PresentMon (MIT), PawnIO (GPL 2, [source](https://github.com/namazso/PawnIO/tree/2.2.0)), PawnIO modules
(LGPL 2.1, [source](https://github.com/namazso/PawnIO.Modules/tree/0.2.12)), and the fonts Saira, Figtree and Bricolage Grotesque (OFL).
