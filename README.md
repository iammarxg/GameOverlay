<div align="center">

<img src="docs/img/logo.svg" width="72" alt="">

# Misfire

**A light performance overlay for PC games**

Shows how your game is running, with and without frame generation, and saves what happened so you can find out why it stuttered.

[![Checks](https://github.com/iammarxg/Misfire/actions/workflows/checks.yml/badge.svg)](https://github.com/iammarxg/Misfire/actions/workflows/checks.yml)
[![Release](https://img.shields.io/github/v/release/iammarxg/Misfire?include_prereleases&label=release&color=10262C)](https://github.com/iammarxg/Misfire/releases)
[![Downloads](https://img.shields.io/github/downloads/iammarxg/Misfire/total?color=10262C)](https://github.com/iammarxg/Misfire/releases)
[![License](https://img.shields.io/github/license/iammarxg/Misfire?color=10262C)](LICENSE)
[![Last commit](https://img.shields.io/github/last-commit/iammarxg/Misfire?color=10262C)](https://github.com/iammarxg/Misfire/commits/main)
![Status](https://img.shields.io/badge/status-first%20beta-FFB27A)
![Windows first](https://img.shields.io/badge/platform-Windows%20first-10262C)
![Rust](https://img.shields.io/badge/built%20with-Rust-10262C)

<img src="docs/img/app.png" alt="The settings window: a preview of the overlay on a night landscape, ten layouts below it, and position, size, background and colours on the right." width="800">

<img src="docs/img/customize.png" alt="The Customize page: a switch for every reading, with its own name, colour, warning and order, next to a live preview." width="800">

<sub>The settings window with sample numbers.</sub>

</div>

## Status

First beta for Windows 10 and 11, 64-bit.
GitHub builds every release from this code and posts it under [Releases](https://github.com/iammarxg/Misfire/releases).

| Works now | Not yet |
|---|---|
| FPS, average, 1% and 0.1% lows, frame time graph, latency, what limits the frame rate | Recordings and JSON export |
| GPU, CPU, VRAM, memory, battery, clock | Installer |
| The resolution a game draws at before DLSS, FSR or XeSS, in DirectX 11 and 12 | |
| 44 readings, each with its own switch, name, colour and warning | Exclusive fullscreen in old games |
| Ten layouts, from a vertical column to a thin bar, and your own | Second screens, phones, USB displays |
| A setting for each game: on or off, layout, position | Linux, handhelds, macOS |
| Separate cards or one panel, nine colour sets or your own | |

Tested on one PC so far, with an NVIDIA card. The AMD and Intel parts follow the makers' documentation and still need someone to try them.

## Using it

1. Start `Misfire.exe`. The settings window opens and an icon appears next to the clock. The app isn't signed yet, so Windows may warn you the
   first time: choose **More info**, then **Run anyway**.
2. Start a game and press **Ctrl + Shift + O**. The overlay stays off everywhere else, and remembers the games you switched it on in.
3. **Ctrl + Shift + L** switches to the next layout.

Closing the window leaves the overlay running. To end it, right-click its icon next to the clock and choose **Quit**.

Games from Steam, Epic, GOG, Xbox and the like appear under **Games** once you've played them, switched off. The shortcut also works in
anything that isn't listed. If you want the overlay in every new game, there is a switch for that in Settings.

Settings are kept in `%APPDATA%\Misfire`. For a portable copy, make a folder called `Misfire data` next to the exe.

## What it does to your games

It loads nothing into a game. Frames come from [PresentMon](https://github.com/GameTechDev/PresentMon), which listens to what Windows reports.
Every reading was measured on its own, against doing nothing, with `examples/cost.rs`, on one PC with an RTX 5070 Ti:

- No sensor changed frame times by a measurable amount: all within 0.06 ms at 4.2 ms a frame.
- PresentMon can also follow the graphics card's work. Switching that on froze the test game for 20 to 44 ms every time, so this app never does.
- Reading frames added at most 0.02 ms a frame, at about 1,000 FPS.
- Finding the render resolution means listening for the textures a game makes. That costs a game about 0.001 ms for each one, and most make few while
  you play. The textures it already has are only asked for in its first 15 seconds, because the list holds a game up for a moment: 1 to 3 ms with 5,000
  textures, about 35 ms with 40,000. Measured with `examples/textures.rs`.
- The overlay on top of a borderless fullscreen test game changed nothing measurable. Windows kept sending the game's picture straight to the screen
  in every frame, and the median frame took 3.61 ms both with and without the overlay. `tools/measure_on_screen.py` repeats this on your PC.
- Not measured yet: the driver part, AMD and Intel cards, variable refresh rate, HDR, and more than one screen.

## Sensors

Everything is built in. GPU readings come from the graphics driver or Windows. CPU temperature and the hotspot of RTX 50 cards can only be read through
a driver, so they are off until you turn them on in settings. That uses the signed [PawnIO](https://pawnio.eu) driver, which comes with the app.

## Building

Needs [Rust](https://rustup.rs) on Windows: `cargo build --release`. Tests: `cargo test`.

To check that a downloaded exe was built here and not changed since: `gh attestation verify Misfire.exe --owner iammarxg`.

[The plan](docs/plan.md) says where this is going, and [AGENTS.md](AGENTS.md) how the code works and what to watch out for.

## License

[MIT](LICENSE). Included parts keep their own: PresentMon (MIT), PawnIO (GPL 2, [source](https://github.com/namazso/PawnIO/tree/2.2.0)), PawnIO modules
(LGPL 2.1, [source](https://github.com/namazso/PawnIO.Modules/tree/0.2.12)), and the fonts Saira, Figtree and Bricolage Grotesque (OFL).
