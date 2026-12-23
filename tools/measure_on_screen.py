"""What the overlay window does to a fullscreen game. Takes the whole screen for about a minute.

    cargo build --release --bin gameoverlay --example testgame
    python tools/measure_on_screen.py

Runs the test game with and without the overlay, in turns, and compares how Windows showed the frames, how long they
took and how long they needed to reach the screen. Any key ends a round early.
"""
import csv
import io
import pathlib
import statistics
import subprocess
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP = ROOT / "target/release/gameoverlay.exe"
GAME = ROOT / "target/release/examples/testgame.exe"
PRESENTMON = next((ROOT / "third_party/presentmon").glob("*.exe"))
HIDDEN = subprocess.CREATE_NO_WINDOW
SECONDS = 8


def round_of(ms: float, overlay: bool) -> list[dict]:
    if overlay:
        subprocess.Popen([APP, "--background"])
        time.sleep(1.5)
    game = subprocess.Popen([GAME, str(SECONDS), str(ms)], stdout=subprocess.DEVNULL)
    # The overlay notices the game and puts itself on top within the first two seconds.
    time.sleep(2.5)
    command = [PRESENTMON, "--process_id", str(game.pid), "--output_stdout", "--no_console_stats", "--no_track_gpu", "--no_track_input"]
    command += ["--session_name", "GameOverlay measuring", "--stop_existing_session", "--timed", str(SECONDS - 4), "--terminate_after_timed"]
    out = subprocess.run(command, capture_output=True, creationflags=HIDDEN).stdout.decode("utf-8", "replace")
    game.wait()
    if overlay:
        subprocess.run([APP, "--quit"])
        time.sleep(1)
    return list(csv.DictReader(io.StringIO(out.lstrip("\ufeff"))))


def numbers(rows: list[dict], column: str) -> list[float]:
    values = []
    for r in rows:
        try:
            values.append(float(r[column]))
        except (KeyError, ValueError, TypeError):
            pass
    return sorted(values)


def main() -> None:
    print(f"{'':<26}{'frames':>8}{'median ms':>11}{'99%':>9}{'99.9%':>9}{'to screen':>11}{'99%':>9}  shown as")
    for name, ms in [("no limit", 0), ("120 FPS", 1000 / 120)]:
        rounds: dict[bool, list[dict]] = {False: [], True: []}
        for overlay in [False, True, True, False] if ms == 0 else [False, True]:
            rounds[overlay] += round_of(ms, overlay)
        for overlay, rows in rounds.items():
            time_, shown = numbers(rows, "MsBetweenPresents"), numbers(rows, "MsUntilDisplayed")
            if not time_ or not shown:
                print(f"{name}: nothing was captured")
                continue
            at = lambda v, share: v[min(int(len(v) * share), len(v) - 1)]
            modes: dict[str, int] = {}
            for r in rows:
                modes[r["PresentMode"]] = modes.get(r["PresentMode"], 0) + 1
            seen = ", ".join(f"{m} {n * 100 // len(rows)}%" for m, n in sorted(modes.items(), key=lambda x: -x[1]))
            label = f"{name}, {'overlay' if overlay else 'nothing'}"
            print(
                f"{label:<26}{len(rows):>8}{statistics.median(time_):>11.3f}{at(time_, 0.99):>9.3f}{at(time_, 0.999):>9.3f}"
                f"{statistics.median(shown):>11.3f}{at(shown, 0.99):>9.3f}  {seen}"
            )


if __name__ == "__main__":
    main()
