"""Built: where Cargo puts this workspace's programs, wherever its target folder is.

Usage: python -B scripts/built.py <program> [release]     prints the program's path, for the .bat files
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def program(name, profile="debug"):
    """The path of a program Cargo built, which has to be there already."""
    asked = ["cargo", "metadata", "--format-version", "1", "--no-deps"]
    target = json.loads(subprocess.run(asked, cwd=ROOT, capture_output=True, check=True).stdout)["target_directory"]
    path = Path(target) / profile / f"{name}.exe"
    if not path.exists():
        sys.exit(f"{path} isn't there: build it first, cargo build -p {name}{' --release' if profile == 'release' else ''}")
    return path


if __name__ == "__main__":
    print(program(*sys.argv[1:]))
