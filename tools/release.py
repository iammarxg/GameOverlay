"""Builds the exe that gets published, into `dist`, with its licences and checksum.

    python tools/release.py

GitHub runs this for every release. It differs from a plain `cargo build --release` in two ways: the folders of whoever
builds it stay out of the exe, and Microsoft's runtime goes in, which a fresh Windows doesn't have.
"""
import hashlib
import os
import pathlib
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"
HOME = pathlib.Path.home()


def main() -> None:
    cargo = pathlib.Path(os.environ.get("CARGO_HOME", HOME / ".cargo"))
    rustup = pathlib.Path(os.environ.get("RUSTUP_HOME", HOME / ".rustup"))
    # The last one that fits counts, so the most general comes first.
    hide = [(HOME, "home"), (rustup, "rustup"), (cargo, "cargo"), (ROOT, "misfire")]
    flags = "\x1f".join(["-Ctarget-feature=+crt-static"] + [f"--remap-path-prefix={folder}={name}" for folder, name in hide])
    build = ["cargo", "build", "--release", "--locked", "--bin", "misfire"]
    subprocess.run(build, cwd=ROOT, env=os.environ | {"CARGO_ENCODED_RUSTFLAGS": flags}, check=True)
    built = (ROOT / "target/release/misfire.exe").read_bytes()
    for folder in (HOME, ROOT):
        for text in {str(folder), folder.as_posix()}:
            if any(text.lower().encode(code) in built.lower() for code in ("utf-8", "utf-16-le")):
                sys.exit(f"{text} is still written inside the exe, so it was not copied to dist.")
    if b"VCRUNTIME" in built.upper():
        sys.exit("The exe still needs Microsoft's runtime, so it was not copied to dist.")
    DIST.mkdir(exist_ok=True)
    shutil.copyfile(ROOT / "target/release/misfire.exe", DIST / "Misfire.exe")
    subprocess.run([sys.executable, ROOT / "tools/licences.py", DIST / "LICENCES.txt"], check=True)
    print(f"dist/Misfire.exe, {len(built) / 1e6:.1f} MB, SHA-256 {hashlib.sha256(built).hexdigest()}")


if __name__ == "__main__":
    main()
