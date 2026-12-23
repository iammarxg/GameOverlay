"""Collects the licence texts of everything inside the exe into one file, which is published next to it.

    python tools/licences.py dist/LICENCES.txt
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
MIT = (ROOT / "LICENSE").read_text(encoding="utf-8").split("\n\n", 2)[2].strip()
LINE = "=" * 100


def crates() -> list[dict]:
    """The Rust packages that end up in the Windows exe, without the ones only used for building."""
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"]
    data = json.loads(subprocess.run(command, cwd=ROOT, capture_output=True, check=True).stdout)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    seen, todo = set(), [data["resolve"]["root"]]
    while todo:
        here = todo.pop()
        if here not in seen:
            seen.add(here)
            todo += [d["pkg"] for d in nodes[here]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((packages[i] for i in seen if i != data["resolve"]["root"]), key=lambda p: (p["name"], p["version"]))


def text_of(p: dict, known: dict[str, str]) -> str:
    """The package's own licence files. Where it may be used under MIT, that one is enough."""
    names = ("license", "licence", "copying", "unlicense")
    files = [f for f in pathlib.Path(p["manifest_path"]).parent.iterdir() if f.is_file() and f.name.lower().startswith(names)]
    if " AND " not in p["license"]:
        files = [f for f in files if "mit" in f.name.lower()] or files
    if files:
        return "\n\n".join(f.read_text(encoding="utf-8", errors="replace").strip() for f in sorted(files))
    if "MIT" in p["license"]:
        return f"MIT License\n\nCopyright (c) {', '.join(p['authors']) or 'the authors of ' + p['name']}\n\n{MIT}"
    if p["license"] in known:
        return known[p["license"]]
    sys.exit(f"{p['name']} has no licence file. Its licence is {p['license']}, so the text must be added here.")


def main() -> None:
    third = ROOT / "third_party"
    fonts = ROOT / "assets/fonts"
    all_crates = crates()

    def borrowed(package: str, file: str) -> str:
        """A well-known text that one of the packages brings along."""
        folder = next(pathlib.Path(p["manifest_path"]).parent for p in all_crates if p["name"] == package)
        return next(folder.glob(file)).read_text(encoding="utf-8")

    known = {"Apache-2.0": borrowed("serde", "LICENSE-APACHE"), "BSL-1.0": borrowed("error-code", "LICENSE*")}
    parts = [
        ("Misfire", "MIT", (ROOT / "LICENSE").read_text(encoding="utf-8")),
        ("PresentMon, https://github.com/GameTechDev/PresentMon", "MIT", (third / "presentmon/LICENSE.txt").read_text(encoding="utf-8")),
        (
            "PawnIO 2.2.0, included unchanged as its maker's setup program",
            "GPL 2, with an exception for programs that only talk to its device",
            "Source: https://github.com/namazso/PawnIO/tree/2.2.0\nSetup: https://github.com/namazso/PawnIO.Setup/tree/2.2.0\n\n"
            + borrowed("self_cell", "*GPL*"),
        ),
        (
            "PawnIO modules 0.2.12 (AMDFamily17, IntelMSR, Nvidia), included unchanged",
            "LGPL 2.1",
            "Source: https://github.com/namazso/PawnIO.Modules/tree/0.2.12\n\n" + (third / "pawnio/COPYING.modules.txt").read_text(encoding="utf-8"),
        ),
    ]
    for name, file in [("Saira", "Saira"), ("Figtree", "fig"), ("Bricolage Grotesque", "bric")]:
        parts.append((f"{name}, a font", "OFL 1.1", (fonts / f"{file}-OFL.txt").read_text(encoding="utf-8")))
    same: dict[str, list[dict]] = {}
    for p in all_crates:
        same.setdefault(text_of(p, known), []).append(p)
    for text, those in same.items():
        names = [f"{p['name']} {p['version']}, {p['repository'] or 'https://crates.io/crates/' + p['name']}" for p in those]
        parts.append(("\n".join(names), " / ".join(sorted({p["license"] for p in those})), text))
    out = "Misfire contains the following parts, each under its own licence.\n"
    for name, licence, text in parts:
        out += f"\n{LINE}\n{name}\n\nLicence: {licence}\n{LINE}\n\n{text.replace(chr(0xFEFF), '').strip()}\n"
    pathlib.Path(sys.argv[1]).write_text(out, encoding="utf-8", newline="\n")
    print(f"{len(parts)} texts for {len(all_crates)} packages and {len(parts) - len(same)} other parts")


if __name__ == "__main__":
    main()
