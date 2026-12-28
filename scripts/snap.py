"""Snap: draws scenes to pictures without a window, several at a time.

Usage: python -B scripts/snap.py <folder> [scene…] [--size 1100x760] [--window tray-menu]
Without a scene it draws them all (crates/broshot/src/fake.rs). Build first: cargo build -p broshot
"""

import argparse
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from built import program

ROOT = Path(__file__).resolve().parent.parent


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("folder", type=Path)
    parser.add_argument("scenes", nargs="*")
    parser.add_argument("--size")
    parser.add_argument("--window")
    asked = parser.parse_args()
    exe = program("broshot")
    # An argument it can't read makes it list the scenes there are.
    names = asked.scenes or scenes()
    asked.folder.mkdir(parents=True, exist_ok=True)

    def draw(name):
        end = f"-{asked.size}" if asked.size else ""
        file = asked.folder / f"{asked.window + '-' if asked.window else ''}{name}{end}.png"
        command = [exe, "--scene", name, "--snap", file]
        command += ["--size", asked.size] if asked.size else []
        command += ["--window", asked.window] if asked.window else []
        done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", errors="replace")
        return None if done.returncode == 0 and file.exists() else f"{name}: {(done.stderr or done.stdout).strip()[-400:]}"

    with ThreadPoolExecutor(max(2, (os.cpu_count() or 4) // 4)) as pool:
        failures = [failure for failure in pool.map(draw, names) if failure]
    print("\n".join(failures + [f"snap: {len(names) - len(failures)} of {len(names)} pictures in {asked.folder}"]))
    return 1 if failures else 0


def scenes():
    source = (ROOT / "crates/broshot/src/fake.rs").read_text(encoding="utf-8")
    listed = source.split("pub const SCENES", 1)[1].split("\n];", 1)[0]
    return [line.split('"')[1] for line in listed.splitlines() if line.startswith('    ("')]


if __name__ == "__main__":
    sys.exit(main())
