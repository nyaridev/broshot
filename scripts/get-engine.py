"""Gets what Broshot reads screenshots with: Cactus' engine and the Mirage model, both at one pinned version, into engine/.
Each file is checked before it's kept, and one that's there and right isn't fetched again. Git leaves them out: they're
large, and not ours.

Usage: python scripts/get-engine.py          (--check only says whether they're there and right)
"""

import hashlib
import io
import os
import sys
import urllib.request
import zipfile
from pathlib import Path

ENGINE = Path(__file__).resolve().parent.parent / "engine"
HUB = "https://huggingface.co/Cactus-Compute"

# ── Pins ──────────────────────────────────
# To move to a newer version: change the address and the sums together, then run `cargo test -p broshot-mirage` and the
# scores (docs/adr/0003-reading-with-mirage.md).
WHEEL = (f"{HUB}/cactus/resolve/d5ad8824d2f5305114f9b2eceb1e7c682b4edfc1/releases/4.2.2/python/"
         "cactus_runtime-4.2.2-py3-none-win_amd64.whl")
WHEEL_SUM = "cedadc582783275ca081971b3d83881bb4636d6e22e6c6311d4f37172f5ff4e2"
# The engine inside the wheel, and its own name here.
INSIDE, DLL = "libcactus.dll", "cactus.dll"
DLL_SUM = "b0e7cdb1258a7463c450376f642ca235fc630e2472ba1b6bf5585a31f86c5841"
MODEL = f"{HUB}/mirage/resolve/3d03cee88c0acbe4e71b94b567ab14e6e55f40c9/mirage.cact"
MODEL_SUM = "4249a0f7515272ff76b9414bec17d7e7daf84b15b66c7fb4f17fce1e66f9f237"


def right(data, wanted):
    return hashlib.sha256(data).hexdigest() == wanted


def fetch(address, wanted):
    print(f"Getting {address.rsplit('/', 1)[1]}…")
    request = urllib.request.Request(address, headers={"User-Agent": "python-urllib"})
    with urllib.request.urlopen(request, timeout=60) as answer:
        data = answer.read()
    if not right(data, wanted):
        sys.exit(f"{address} isn't the file this version of Broshot was made with, so it wasn't kept.")
    return data


def engine():
    with zipfile.ZipFile(io.BytesIO(fetch(WHEEL, WHEEL_SUM))) as wheel:
        name = next(name for name in wheel.namelist() if name.endswith(f"/{INSIDE}") or name == INSIDE)
        return wheel.read(name)


def main():
    wanted = [(DLL, DLL_SUM, engine), ("mirage.cact", MODEL_SUM, lambda: fetch(MODEL, MODEL_SUM))]
    missing = [(name, total, get) for name, total, get in wanted
               if not (ENGINE / name).exists() or not right((ENGINE / name).read_bytes(), total)]
    if "--check" in sys.argv[1:]:
        if missing:
            sys.exit(f"engine/ lacks {' and '.join(name for name, *_ in missing)}: run python scripts/get-engine.py")
        return
    ENGINE.mkdir(exist_ok=True)
    for name, total, get in missing:
        data = get()
        if not right(data, total):
            sys.exit(f"{name} isn't the one this version of Broshot was made with, so it wasn't kept.")
        # Whole or not at all: a half-written one would look like the engine.
        part = ENGINE / f"{name}.part"
        part.write_bytes(data)
        os.replace(part, ENGINE / name)
    print("The engine and the model are in engine/.")


main()
