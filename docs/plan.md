# Plan

Started 23 December 2026 and updated as things get built and measured. "Checked" means it was read in the source or tried on one Windows 11 PC.
"To prove" means it is a good bet that still needs a test in real games.

## Why build it

A light overlay that doesn't inject is no longer new. These come closest, all free and MIT licensed:

| | [CapFrameX](https://github.com/CXWorld/CapFrameX) 1.9.3 | [FastestMon](https://github.com/Ruventium/FastestMon) 1.5 | [FrameKit](https://github.com/N3EONN/FrameKit) |
|---|---|---|---|
| Made with | .NET 11, 66 to 75 MB | Rust, about 2 MB | Rust, about 27 MB |
| Injects into games | By default, with a hook-free option | No | No |
| Layout editor | Tiles, 52 designs | Drag seven blocks | Full canvas with layers and expressions |
| Frame generation | [Only with its in-game renderer](https://github.com/CXWorld/CapFrameX/releases/tag/v1.9.3) | XeSS and AFMF labels, estimates for the rest | Not mentioned |
| Recording | JSON, deep analysis | CSV, comparing two runs | CSV with a summary |
| Explains stutter | No, as far as we found | Names one of a few causes: heat, throttling, CPU or GPU limit | No, as far as we found |
| Systems | Windows | Windows | Windows |

FastestMon and FrameKit are weeks old with almost no users yet, and they are moving fast. So this one needs better reasons to exist:

1. **It explains stutter further.** Shader compiling, VRAM, disk and memory as well as heat and load, how sure it is, and one
   file to send to a friend, a forum or an AI assistant.
2. **It is easy to read and arrange.** Widgets in fixed sizes like a phone's home screen, and plain names.
3. **It goes beyond a Windows monitor.** Handhelds, Linux, phones and small USB screens.

Where their MIT code solves a hard part, reuse it with credit instead of writing it again.

## How it works on Windows

**Reading frames.** Windows already reports every frame a game presents. [PresentMon](https://github.com/GameTechDev/PresentMon)
(MIT) turns those reports into frame times without touching the game.

- Checked: PresentMon 2.6.1 captured frames without administrator rights from an account in the Performance Log Users group.
- Checked: its default settings also follow the graphics card's work, and switching that on froze a test game for 20 to 44 ms in
  16 of 16 tries. Without it there was no freeze in 21 tries. The app never turns it on, and uses the graphics card's load to tell what limits FPS.
- Checked: following frames only until the game hands them over takes about 1% of one CPU core. Following them to the screen takes
  about 5%, so that only happens for the first seconds of a game and while latency is shown. Either added at most 0.02 ms a frame at about 1,000 FPS.
- The installer asks for administrator approval once to add that permission. The portable version asks too, or runs without FPS.

**Real and generated frames.** This differs by technology, and the overlay says so when it can't tell.

| Technology | From outside the game | State |
|---|---|---|
| DLSS frame generation | [NVIDIA requires Reflex markers](https://github.com/NVIDIA-RTX/Streamline/blob/main/docs/ProgrammingGuideDLSS_G.md) in every game that has it. The markers [carry a frame number](https://github.com/NVIDIA-RTX/Streamline/blob/main/source/plugins/sl.pcl/pclstats.h) that Windows lets other programs read, so counting them gives the rendered rate. FastestMon already [estimates it from these markers](https://github.com/Ruventium/FastestMon/blob/HEAD/docs/GUIDE.md). | Works in one game with 3x, comparing it with the game's own count is still to do. On RTX 50 cards the frames arrive in bunches, so smoothness is timed on the screen |
| XeSS frame generation, AMD AFMF | PresentMon [labels each frame](https://github.com/GameTechDev/PresentMon/releases/tag/v2.3.0) | To prove |
| FSR frame generation | Labelled by [AMD's newer DX12 version](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/blob/main/Kits/FidelityFX/docs/techniques/frame-interpolation-swap-chain.md). PresentMon's development code reads it, 2.6.1 doesn't yet. | To prove, newer games only |
| NVIDIA Smooth Motion, Lossless Scaling | No reliable signal found | Show "can't tell" |

**DLSS, FSR and XeSS upscaling.** The files a game has loaded show what it could use, not what is on. NVIDIA's driver also
[reports DLSS state for a process](https://github.com/NVIDIA/nvapi/blob/main/nvapi.h), including mode and scale, when the
setting is overridden in the NVIDIA app.

- Checked: DirectX 11 and 12 tell Windows the size of every texture a game makes. The size most of them share, and that has a depth texture, is the
  one the game draws at. In a real game with DLSS Quality at 2560×1440 it was 1712×960 in 168 textures, against 53 at the full size.
- Checked: listening costs about 0.001 ms for each texture made or freed. Asking for the ones that exist already froze that game for 231 ms, so it is only
  done in a game's first 15 seconds. A game that was running before shows its render resolution once its graphics settings change.
- Not possible this way: Vulkan and OpenGL, and the size of each moment with dynamic resolution.
- Which upscaler is on isn't shown yet. The driver only says so for DLSS.

**Drawing.** A small see-through window that clicks pass through, redrawn only when a number changes.

- It can't appear over true exclusive fullscreen. Most modern games use borderless or optimized fullscreen, where it can.
- Any window over a game can make Windows compose the picture, which can add latency or stop variable refresh rate.
  Checked on one PC (Windows 11, RTX 5070 Ti, one 1440p screen at 143 Hz) with `tools/measure_on_screen.py`: the game kept its direct way to the
  screen, "Independent Flip", in 100% of frames with the overlay shown. The median frame took 3.61 ms with and without it, at 277 FPS, and the time from
  handing a frame over to seeing it was 0.61 ms with the overlay and 0.67 ms without, which is within the noise. To prove: variable refresh rate, HDR,
  two screens, older cards, Windows 10.
  [Another project's test](https://github.com/tienduc120/overlay-monitor/blob/main/docs/adr/0016-overlay-presentation.md) saw no
  difference either. Where it does cost something, the overlay should warn and offer a second screen or recording only.

## Anti-cheat and games run as administrator

- The overlay doesn't load code into the game, read its memory or send it input, and the basics need no driver. That avoids
  the usual reasons for trouble. No tool can promise more, because each game sets its own rules.
- When an anti-cheat is running, the app skips every optional check that would open the game's process, and says which
  readings are missing because of it. Easy Anti-Cheat, BattlEye, Vanguard, Ricochet and FACEIT each get a test before 1.0.
- Checked: a normal program can still read the exe name of a program running as administrator, and still sees frames from
  processes it isn't allowed to open. It can't see which files they loaded, so upscaler hints are missing there.
- Some games block this kind of frame reading. [PresentMon 2.5](https://github.com/GameTechDev/PresentMon/releases/tag/v2.5.0) added a way round it for certain titles.
- To prove: shortcuts and the overlay window over a game running as administrator.

## Every game, old and new

| Game | Reading frames | Showing the overlay |
|---|---|---|
| DirectX 9 to 12, Vulkan and OpenGL, windowed or borderless | From outside | From outside |
| The same in true exclusive fullscreen | From outside | Not possible from outside |
| DirectX 8 and older, DirectDraw | To prove | Usually exclusive fullscreen, so not from outside |

Where it can't show from outside, there are three ways round it: borderless mode, a second screen or phone, or an optional
**in-game mode** that draws inside the game as RTSS does. That mode is off by default, turned on game by game, and refuses to
start when it finds an anti-cheat. It is meant for old offline games. It comes right after the first beta, so that every game is covered.

It would be a separate download. Vanguard [reportedly](https://www.windowsdigitals.com/vanguard-blocking-rivatuner-rtss-valorant-league/)
warns or blocks when RTSS is merely running (one press report, no Riot statement found), so the main app shouldn't contain
any code for drawing inside games.

Every game the app has seen is in a list with an on/off switch for the overlay and its own layout.

## Sensors

| Level | What you get | What it needs |
|---|---|---|
| Built in | CPU and GPU load, clocks and power, busiest thread, memory, VRAM, GPU temperature and fan, network, disk, battery | Nothing extra |
| Frames | FPS, frame times, latency, shader compiling in DirectX 12 games | One administrator approval |
| Shared | CPU temperature, motherboard fans, voltages | HWiNFO, LibreHardwareMonitor or Afterburner already running |
| Driver | CPU temperature and RTX 50 hotspot now, fans and voltages later | One administrator approval. The signed [PawnIO](https://github.com/namazso/PawnIO) driver comes with the app |

- **CPU power needs no driver** on recent Windows 11. Checked on one AMD processor, still to test on Intel.
- **CPU temperature does.** Without it the overlay shows a dash and explains why.
- **RTX 50 cards** hide two temperatures from NVIDIA's public library. Memory temperature still comes from an undocumented call in the driver
  (checked on a 5070 Ti). The hotspot is read from the card itself by PawnIO's NVIDIA module (built, to prove).
- **The driver part** is a small Windows service that runs only while a game is watched. It sits in a folder only administrators can
  change, takes no input besides "read now", and hands over nothing but numbers.
- **AMD** goes through the library in AMD's driver, and **everything else** through what Windows shows in Task Manager. Neither has met real AMD or Intel hardware yet.
- **FACEIT** blocked PawnIO until version 2.1.0. The included one is 2.2.0.
- **A game's VRAM budget** can be read from outside, but needs a permission that protected games may refuse.
- Only what is on screen or being recorded is read, once a second by default, on its own thread.

Checked with `examples/cost.rs`, which draws a real load into a hidden window and compares every reading with doing nothing: all stayed
within 0.06 ms at 4.2 ms a frame, and the longest frames were no longer either. Finding the busiest thread takes 8 ms of processor time, so it
happens every third second, on a thread that gives way to the game. NVIDIA's PCIe speed reading takes 31 ms, so it is left out.

## Overlay and editor

[The mockup](mockup.html) shows the idea. Open it in a browser and turn on **Edit layout**.

- **Sizes:** from small to extra tall, and wide. A bigger widget shows more, not just larger text.
- **Every reading has a switch** on the Customize page. A widget grows when it needs room for one more and shrinks again without it.
- **Placing:** free or snapped to a grid, with the mouse or arrow keys.
- **Default:** one vertical column in the top left corner.
- **Ready-made layouts:** Everything, Essentials, Bar (a thin line at the top), Tiny, Two columns, Game only, PC only, Graph, Handheld and List.
- **Background:** a card for each widget, or one panel with the gaps closed. The panel follows whatever shape the widgets make.
- **Off until asked:** the overlay shows only in games it was switched on in, never in other programs by itself. A game is what sits in a store's
  folder or on Windows' own list. Covering the screen isn't enough, because screenshot tools and videos do that too.
- **For each game:** an on/off switch, and its own layout and position, picked by the game's exe.
- **Frame generation:** a filled block for the rendered frame and an outlined one for each generated frame.
- **Clearer names than VODKA's:** "Rendered" for "real FPS", and "What's limiting FPS" with one suggestion. "Windows budget"
  becomes "VRAM this game may use". "Copied per frame" and the pipeline count come from inside VODKA's own renderer, so an
  outside tool can't show them for other games. It can show when a DirectX 12 game is compiling shaders.

## Recordings

One JSON file for each session, small enough to paste into a chat with an AI assistant:

1. `summary`: average, median, 1% low, 0.1% low, longest frame, number of stutters, what limited the frame rate and for how long.
2. `system` and `game`: hardware, drivers, Windows build and settings, exe name and version, graphics API, resolution.
3. `stutters`: when each happened, how long it took, and what CPU, GPU, VRAM, memory, disk and shader compiling were doing
   before and during it.
4. `series`: one row a second, with units in the field names, such as `gpu_temp_c`.

It lists what happened at the same time and how sure it is, never a guess dressed up as the cause. A reading that wasn't
available is `null`, not 0. Loading screens and switching windows are marked, so they don't count as stutter, and a shortcut
marks "I felt it now".

Every frame can go in a separate CSV file with PresentMon's column names, so other tools can open it. User names, the PC's name, serial
numbers, addresses and window titles are left out. A **Copy for AI** button
puts the summary and stutters on the clipboard with a short explanation of the fields.

**Always on, if wanted:** the last few minutes are kept in memory, so a shortcut can save a stutter that already happened.

**Definitions.** 1% low is the average of the slowest 1% of frames, and it only appears after 1,000 frames (10,000 for 0.1%).
A stutter is a frame that takes at least twice as long as the frames around it and at least 8 ms longer. Tools differ on
these, so each file says which definition it used.

## Other screens

1. **Second monitors**, including the long 1920×480 ones: a full-screen layout.
2. **Phones and tablets:** a page on the home network. Off by default, with a code to connect.
3. **USB smart screens** (the 3.5" Turing type and similar): a new driver written from the protocol. The
   [existing project](https://github.com/mathoudebine/turing-smart-screen-python) is GPL-3.0, so its code can't be copied here.
4. **Homemade ESP32 displays:** the same data as JSON.

## Other systems

- **Linux:** a small Vulkan layer for frame times, which works on read-only systems such as SteamOS and Bazzite. Drawing depends
  on the desktop: KDE and Hyprland allow overlays, GNOME doesn't.
- **Steam Deck in Game Mode:** ordinary windows don't show over games, so it has to use the same route as MangoHud.
- **macOS:** sensors and an overlay are possible, but Apple blocks reading another game's frame times. FPS would be approximate
  or come from Apple's own display.

## Order of work

1. **First beta** (built). Overlay, layouts and editor, a setting for each game, GPU and CPU readings, frame generation from markers, portable exe.
2. **Prove it in games.** What the overlay window does to latency and variable refresh rate, frame generation counts in games with DLSS, FSR and XeSS,
   a game run as administrator, games with an anti-cheat, and old DirectX 8 and 9 games. Compare the cost with Afterburner and RTSS.
3. **Every game.** In-game mode for exclusive fullscreen in old games, chosen automatically where it is safe.
4. **Recordings.** JSON export, stutter list, a viewer, comparing two sessions. Installer.
5. **More sensors and screens.** Fans and voltages, side screens, phones, USB screens.
6. **Linux and handhelds, then macOS.**

## Limits to hold

- Less than 1% of the whole CPU, under 60 MB of memory with the overlay showing, and no measurable change in average or 1% low FPS.
- The settings window closes fully, so only the small overlay part runs during a game.
- Rust with egui. The overlay is drawn directly with Windows, without egui, to keep it small.
