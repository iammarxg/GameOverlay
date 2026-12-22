<div align="center">

<img src="docs/img/logo.svg" width="72" alt="">

# Cornerman

**A light performance overlay for PC games**

Shows how your game is running, with and without frame generation, and saves what happened so you can find out why it stuttered.

[![Checks](https://github.com/iammarxg/cornerman/actions/workflows/checks.yml/badge.svg)](https://github.com/iammarxg/cornerman/actions/workflows/checks.yml)
[![Release](https://img.shields.io/github/v/release/iammarxg/cornerman?include_prereleases&label=release&color=10262C)](https://github.com/iammarxg/cornerman/releases)
[![Downloads](https://img.shields.io/github/downloads/iammarxg/cornerman/total?color=10262C)](https://github.com/iammarxg/cornerman/releases)
[![License](https://img.shields.io/github/license/iammarxg/cornerman?color=10262C)](LICENSE)
[![Last commit](https://img.shields.io/github/last-commit/iammarxg/cornerman?color=10262C)](https://github.com/iammarxg/cornerman/commits/main)
![Status](https://img.shields.io/badge/status-planning-FFB27A)
![Windows first](https://img.shields.io/badge/platform-Windows%20first-10262C)
![Rust](https://img.shields.io/badge/built%20with-Rust-10262C)

<img src="docs/img/mockup.png" alt="Mockup of the overlay in the corner of a game: frame rate with rendered frames, a frame time graph, what is limiting the frame rate, GPU and CPU." width="712">

<sub>A mockup with made-up numbers. Download <a href="docs/mockup.html">docs/mockup.html</a> and open it in a browser to move the widgets around.</sub>

</div>

## Status

Planning. There is nothing to download yet, but you can read [the plan](docs/plan.md). The first betas will be Windows programs built by hand and posted under
[Releases](https://github.com/iammarxg/cornerman/releases).

## What it is meant to do

- **Show real and generated frames apart.** One number for what reaches the screen, one for what the game rendered.
- **Stay out of the game.** By default no code is loaded into the game, and no driver is needed for the basics.
- **Fit your screen.** Widgets come in small, medium, large and wide. Drag them freely or snap them to a grid, and give each game its own layout or switch the overlay off there.
- **Explain itself.** Plain names, and a line that says what is limiting the frame rate.
- **Record and export.** A session becomes a JSON file with a summary, every stutter and what the PC was doing at the time. People and AI assistants can both read it.
- **Work elsewhere too.** Handhelds, second screens and small USB displays, then Linux and macOS.

## License

[MIT](LICENSE)
