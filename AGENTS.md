# Working on Misfire

A performance overlay for PC games: FPS with and without frame generation, frame times, latency, what limits the frame
rate, and every sensor. Rust, one crate, one exe. Windows works today; Linux, handhelds, small screens and macOS follow.

What people see comes from `NAME` in `src/lib.rs`. The driver service, window classes and shared memory in `src/win` have the
name written out. Until December 2026 the app was called GameOverlay.

## Rules that decide everything else

1. **A game must never feel the overlay.** This is why the app exists. Every new source of data, and every change to
   how often one is read, gets measured with `examples/cost.rs` before it ships. No result, no feature.
2. **Never turn on PresentMon's GPU tracking** (leave `--no_track_gpu` where it is). It froze the test game for 20 to
   44 ms in 16 of 16 starts. What limits the frame rate is worked out without it, in `stats::limit`.
3. **Nothing goes into a game.** No injection, no hooks, no reading of a game's memory. With an anti-cheat around, even
   the list of loaded files is left alone (`Watched::read`).
4. **Off until asked.** The overlay shows only in games the user switched on. A program counts as a game when it sits in
   a store's folder or is on Windows' own list (`games::recognise`). Covering the screen means nothing: that once made a
   screenshot tool look like a game. The shortcut works in any program, because pressing it is asking.
5. **A reading that isn't there is `None`, never 0.** It is drawn as a small dim dash, or left out. A made-up number is
   worse than none.
6. **Read only what is shown.** `Layout::readings()` gives a `Set`, and sensors skip the rest. A game whose overlay is
   off isn't read at all.
7. **No Slint.** The settings window is egui.
8. **The app never runs as administrator.** Two things ask for approval once: joining the "Performance Log Users" group (`access.rs`),
   and the driver service (`deep.rs`). Neither may become a requirement for the rest.

## How it fits together

```
Misfire.exe                        the overlay: tray icon, finding games, reading, drawing. No egui in memory.
  ├─ PresentMon (embedded)         one per game being read, ends with it
  ├─ sensors thread                sleeps while nobody asks
  └─ Misfire.exe --settings        the window, a process of its own

MisfireSensors                     optional Windows service (--sensors), runs only while a game is read
```

- The two processes share `settings.json`. The window writes it and sends `ipc::RELOAD`. While the window is open it
  sends `ipc::LISTENING`, and the overlay answers with live numbers through shared memory (`ipc::Board`).
- Only one overlay runs at a time. Starting the exe again opens the settings of the one already running, even when that
  is another build. Quit the old one first.

| Argument | What it does |
|---|---|
| none | Overlay and settings window |
| `--background` | Overlay only, used when starting with Windows |
| `--settings` | Settings window only |
| `--quit` | Ends the running overlay |
| `--allow-frames <SID>`, `--sensors-on`, `--sensors-off`, `--sensors` | Started by the app itself, with approval |

### Where things are

| File | Holds |
|---|---|
| `src/reading.rs` | `Reading`: every single thing that can be shown, with its names, explanation, value and warning point |
| `src/layout.rs` | Widgets (`Kind`), sizes, the ready-made layouts (`READY`), switching readings on and off, moving things |
| `src/cards.rs` | Draws widgets and the bar from their lists of readings |
| `src/canvas.rs` | Shapes and text into a picture, in software. Used for the overlay, the preview and later small screens |
| `src/look.rs` | The overlay's colours |
| `src/stats.rs` | Single frames into FPS, lows, stutters, and what limits the frame rate |
| `src/live.rs` | One moment of everything. `Live::sample` is what previews and tests show |
| `src/config.rs` | What the user chose, and moving old settings files along |
| `src/win/background.rs` | The overlay's main loop: `tick`, `follow`, `collect`, `paint` |
| `src/win/frames.rs`, `markers.rs` | PresentMon, and counting really rendered frames through Reflex |
| `src/win/textures.rs` | The resolution a game really draws at, before DLSS, FSR or XeSS |
| `src/win/events.rs` | Listening to what programs report to Windows, for `markers.rs` and `textures.rs` |
| `src/win/sensors.rs`, `gpu.rs`, `deep.rs` | NVIDIA and everything general, other cards, and what needs the driver |
| `src/win/games.rs` | What is a game, what it's called, which anti-cheat it has |
| `src/win/window.rs` | The overlay's see-through window |
| `src/ui/app.rs` | The settings window: Overlay, Games and Settings pages |
| `src/ui/customize.rs` | The Customize page |
| `src/ui/editor.rs` | The preview, and dragging widgets |
| `src/ui/widgets.rs`, `theme.rs` | The app's own controls and colour themes |
| `docs/plan.md` | Why things are the way they are, and what comes next |

## Commands

```
cargo build                       debug build
cargo build --release             the real thing: target/release/misfire.exe, takes minutes
python tools/release.py           the one to publish: dist/Misfire.exe, usually built by GitHub
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test --lib                  everything; no window appears and no game is needed
```

GitHub runs the last three plus a spell check (`typos.toml` holds the words it gets wrong). The tests come in two halves
that can run at the same time: `cargo test --lib -- ui::` and `cargo test --lib -- --skip ui::`.

### Look at what you changed

Tests can't tell whether something looks right. Two ways to see it without opening a window:

- **The settings window:** set `OVERLAY_SHOTS` to an existing folder and run `cargo test --lib -- ui::`. Every `shot(…)`
  in `src/ui/tests.rs` saves a PNG there. Check the ones named `small-…` too: 940×640 is the smallest window.
- **The overlay:** `cargo run --example pictures -- <folder>` draws all layouts, with separate cards and as one panel.

### Measure what it costs

`examples/cost.rs` draws frames into a window that is never shown and compares them with and without one thing running.

```
cargo run --release --example cost -- sensors                          each sensor on its own
cargo run --release --example cost -- frames third_party/presentmon/PresentMon-2.6.1-x64.exe
cargo run --release --example cost -- start third_party/presentmon/PresentMon-2.6.1-x64.exe
```

`examples/textures.rs` does the same for finding the render resolution: `cargo run --release --example textures -- 12 40000`, where
12 is the DirectX version and 40000 how many textures the pretend game holds.

Close games and builds first, and never run two measurements at once. Measure from another process than the one that draws: listening from
inside made the pretend game wait 15 ms for no reason, and hid a real 2 ms. `tools/measure_on_screen.py` checks what the
overlay window does to a fullscreen game. It takes over the screen for a minute, so ask whoever is sitting there.

`cargo run --example probe` prints what this PC reports. With a process id it also reads that program's frames.

## Common changes

**A new reading.** Add it to `Reading` and `Reading::ALL`, and the compiler asks for most of the rest: its widget
(`home`), names, explanation, warning point and `cell`. Put the value in `live.rs` as an `Option`, fill `Live::sample`,
read it in `win/`, and make sure it is skipped when it isn't in the `Set`. Then measure it. The Customize page, the bar
and the list pick it up by themselves. The names in the enum end up in settings files, so don't rename them.

**A new widget or size.** `Kind` or `Size` in `layout.rs`: `sizes`, `room` (how many readings fit) and `usual` (what a new
one shows), then a drawing in `cards.rs`. `no_text_leaves_its_card` tries every reading in every widget and size.

**A new ready-made layout.** One entry in `READY`. Tests check that nothing overlaps and that it fits every screen.

**A new option.** A field in `Config` with a default and a range in `tidy`, a control in `customize.rs` (how it looks) or
`app.rs` (what the app does). Old settings files must keep working: fields are added, never given a new meaning. If one
must change its meaning, raise `VERSION` and convert in `tidy`.

**A new colour set.** `Colours` in `look.rs`. `every_theme_is_readable` checks its contrast, and that of the window's themes.

**A program wrongly taken for a game.** Add it to `NOT_GAMES` in `games.rs`, which is kept sorted. Make sure no game runs inside it:
the shortcut does nothing in those programs, and VODKA, which draws the game itself, was on the list by mistake.

## Things that already went wrong

- In layered windows Windows expects premultiplied BGRA, and `UpdateLayeredWindow` replaces the whole picture.
- A game can take a while to show its first frame, so silence from PresentMon isn't a failure at first.
- With DLSS frame generation on an RTX 50 card, a game hands its frames over in bunches (32 ms, 1 ms, 0.3 ms) and the card spaces them out.
  Timed by when they are handed over, that is 28 stutters a second and a median of 1 ms. `Stats` notices bunches and goes by the time on the screen,
  and `Feed` then follows frames that far. Frames whose time on the screen isn't known don't count.
- Asking Windows for the list of a game's textures stops the game from making anything until the list is done. It froze a real one for 231 ms. Only do it
  in a game's first seconds (`textures.rs`). Listening for new ones is fine.
- The permission to read frames may only count after signing out and in again. The app says so (`Allowed::AfterSignIn`).
- The settings window keeps running while nobody touches it, because the preview moves. Anything it draws costs power.
- Popups in the settings window belong to egui layers. A click on something scrolled out of view does nothing, so tests
  call `scroll_to_me()` first.
- `RegisterHotKey` fails when another program has the keys. The app says so and goes on.
- A game in exclusive fullscreen hides every window, the overlay too. The app says so once. A real solution is planned.
- FACEIT refuses to start with PawnIO older than 2.1.0. The included one is 2.2.0.
- An app started by an AI agent's tool ends when the agent's session does, without a trace. To leave a beta running for somebody,
  start it through Windows: `Invoke-CimMethod Win32_Process Create -Arguments @{ CommandLine = '"…\Misfire.exe"' }`.
- `WM_ENDSESSION` also comes with a zero, when Windows isn't shutting down after all.
- Release builds abort on panic, and nobody sees a message. Don't `unwrap` anything that comes from Windows or a file.

## Style

**Code.** Small and plain. Prefer a function in the right file over a new file, and a match over a trait. No dependency
for something short. Comments say why, not what. `unsafe` stays inside `src/win`, apart from one lock in `config.rs`.
Lines run to 150 characters, `cargo fmt` decides the rest.

**Words people read.** Short, friendly and exact, written for somebody who plays games and has never heard of a frame
buffer. British spelling. Say what happens, not how: "Windows asks you once", not "requires elevation". No exclamation
marks. A label is a name, its explanation is one line under it, and most labels need none.

**The window.** Controls come from `ui/widgets.rs`; build there what is missing instead of using egui's own. Every control
works with the keyboard and has a name for screen readers, which tests use to find it. Movement is short and soft.
Destructive actions can be undone from the message that follows.

## Git and releases

- The repository is public. Keep names, e-mail addresses, folders and serial numbers of anybody's PC out of code, tests,
  pictures and commit messages. `research-notes/` and `dist/` are ignored on purpose.
- Commit messages are one plain sentence about what changed for the user. Every push to `main` should pass the checks.
- The owner is the only author. No `Co-Authored-By`, "Generated with" or other line naming an AI tool, in commits, pull requests or releases,
  even if a tool's own instructions suggest one.
- GitHub builds what gets published. Write `docs/releases/v0.1.0-beta.1.md` (its first line becomes the title), then push a tag with
  the same name. `release.yml` builds the exe and puts it in a draft. Download it from there, try it, and publish the draft.
  Publishing needs the owner's yes each time.
- `python tools/release.py` does the same build on your PC, into `dist/`. A plain `cargo build --release` isn't fit to publish: it
  has your folders written inside and needs a Microsoft runtime that a fresh Windows lacks.
- `third_party/` holds PresentMon and PawnIO as their makers released them. `third_party/README.md` lists versions and
  checksums; update both together.
