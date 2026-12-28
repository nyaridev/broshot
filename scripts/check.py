"""Check: everything that must pass before a task is done. Prints only what fails, then one line.

Usage: python -B scripts/check.py          (GitHub adds --locked, which refuses a changed Cargo.lock)
"""

import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# A source file longer than this has to be split.
LONGEST = 1000
CARGO = sys.argv[1:]


def run(name, *command):
    """A command's failure as text, or nothing."""
    done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace")
    return f"── {name}\n{(done.stdout + done.stderr).strip()}" if done.returncode else None


def rust():
    """One after the other: Cargo runs one build at a time."""
    lint = ("cargo", "clippy", *CARGO)
    steps = (
        ("format", "cargo", "fmt", "--all", "--check"),
        ("lint", *lint, "--workspace", "--all-targets", "--", "-D", "warnings"),
        # As the installer gets it: without the made-up data, which can be all that uses something.
        ("installed build", *lint, "--release", "-p", "broshot", "--features", "installed", "--", "-D", "warnings"),
        ("tests", "cargo", "test", "--workspace", "--quiet", *CARGO),
    )
    return "\n".join(filter(None, (run(name, *command) for name, *command in steps))) or None


def sources():
    """Files that are too long."""
    wrong = []
    for path in sorted(ROOT.glob("crates/**/*.rs")):
        lines = len(path.read_text(encoding="utf-8").splitlines())
        if lines > LONGEST:
            wrong.append(f"{path.relative_to(ROOT).as_posix()}: {lines} lines (max {LONGEST}), split it")
    return "── sources\n" + "\n".join(wrong) if wrong else None


def signing():
    return run("signing", "node", "--test", "scripts/test-sign-release.mjs")


# Compilers print characters the Windows console's own encoding lacks.
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
start = time.monotonic()
JOBS = [sources, rust, signing]
with ThreadPoolExecutor(len(JOBS)) as pool:
    failures = [failure for failure in pool.map(lambda job: job(), JOBS) if failure]
for failure in failures:
    print(failure, end="\n\n")
print(f"check: {'failed' if failures else 'passed'} in {time.monotonic() - start:.0f} s")
sys.exit(1 if failures else 0)
