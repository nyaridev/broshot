"""Smoke test: runs the real app and checks what unit tests can't: a screenshot is saved where the preset says and read by
Mirage, an area is selected with the mouse, a missing folder loses nothing, the window opens, a second start brings back
the running copy, closing keeps it in the tray or ends it as the settings say, and starting at sign-in stays out of the
way. It runs on a hidden desktop with settings and files of its own. A made-up picture is its screen, so it never sees the
real one, takes no hotkeys and copies nothing.

Usage: python -B scripts/smoke.py [path to broshot.exe]
Default: the debug build. Build it first: cargo build -p broshot -p broshot-mirage
"""

import json
import os
import sqlite3
import struct
import sys
import tempfile
import time
import zlib
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from pathlib import Path

if sys.platform != "win32":
    sys.exit("The smoke test runs on Windows only.")

import hidden
from built import program
from hidden import USER32, Run, press, until

ROOT = Path(__file__).resolve().parent.parent
WIDTH, HEIGHT = 640, 400
SELECTION = "BroshotSelection"


# ── Made-up settings and files ────────────
def settings(folder, shots=None, mirage=False, **preferences):
    """A data folder with its settings, which save to `shots`."""
    data, shots = folder / "data", Path(shots or folder / "shots")
    data.mkdir()
    if shots.parent == folder:
        shots.mkdir()
    preferences = {"checkForUpdates": False, "startWithSystem": False, "closeToTray": True, **preferences}
    preset = {"id": 1, "name": "Test", "folder": str(shots), "pattern": "{year}/{preset}_{width}x{height}", "format": "png"}
    (data / "settings.json").write_text(json.dumps({
        "presets": [preset], "preset": 1, "library": {"ready": True}, "mirage": {"on": mirage}, "preferences": preferences,
        "capture": {"after": {"save": True, "copy": False, "copyText": False, "edit": False, "choose": False}},
    }), encoding="utf-8")
    return data


def screen(folder):
    """The picture that stands for the screen: a red square on white."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    white, red = b"\xff\xff\xff", b"\xff\0\0"
    rows = b"".join(b"\0" + b"".join(red if 100 <= x < 300 and 100 <= y < 300 else white for x in range(WIDTH))
                    for y in range(HEIGHT))
    head = struct.pack(">IIBBBBB", WIDTH, HEIGHT, 8, 2, 0, 0, 0)
    path = folder / "screen.png"
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
    return path


def size(path):
    return struct.unpack(">II", path.read_bytes()[16:24])


def start(exe, folder, data, *args):
    return Run(exe, "--data-dir", data, "--screen", screen(folder), *args)


def minimized(window):
    """Clicks Minimize, in the header, until it works: the window takes no clicks until its opening effect is over."""
    if USER32.IsIconic(window):
        return True
    press(window, -96, 24)
    time.sleep(1)
    return False


def saved(shots, count=1):
    """The screenshots there, once there are this many whole ones."""
    found = sorted(shots.rglob("*.png"))
    return found if len(found) >= count else None


# ── Checks ────────────────────────────────
def check_a_screenshot_is_saved_and_read(exe, folder):
    data = settings(folder, mirage=True)
    run = start(exe, folder, data)
    try:
        until("window", run.window)
        assert start(exe, folder, data, "--pick=screen").exited(60)
        first = until("saved screenshot", lambda: saved(folder / "shots"))[0]
        assert first.parent.name.isdigit() and first.name == f"Test_{WIDTH}x{HEIGHT}.png", f"saved as {first}"
        assert size(first) == (WIDTH, HEIGHT)
        # The same name again gets a number, and the first file stays as it was.
        before = first.read_bytes()
        assert start(exe, folder, data, "--pick=screen").exited(60)
        until("second screenshot", lambda: saved(folder / "shots", 2))
        assert first.read_bytes() == before, "the first screenshot was written over"
        if (ROOT / "engine/cactus.dll").exists():
            until("reading by Mirage", lambda: described(data) == 2, 40)
        else:
            print("The reading by Mirage is skipped: python scripts/get-engine.py")
    finally:
        run.end()


def described(data):
    """How many screenshots the catalog has a description of."""
    try:
        with closing(sqlite3.connect(f"file:{(data / 'library.db').as_posix()}?mode=ro", uri=True)) as catalog:
            return catalog.execute("SELECT count(*) FROM shots WHERE description <> ''").fetchone()[0]
    except sqlite3.Error:
        return 0


def check_an_area_is_selected(exe, folder):
    data = settings(folder)
    run = start(exe, folder, data)

    def select():
        return run.find(lambda window: hidden.text(USER32.GetClassNameW, window) == SELECTION)

    try:
        until("window", run.window)
        assert start(exe, folder, data, "--pick=area").exited(60)
        window = until("selection", select)
        # Escape takes nothing.
        USER32.PostMessageW(window, hidden.WM_KEYDOWN, hidden.VK_ESCAPE, 0)
        until("closed selection", lambda: not select())
        assert start(exe, folder, data, "--pick=area").exited(60)
        window = until("selection again", select)
        for message, x, y in ((hidden.WM_MOUSEMOVE, 100, 100), (hidden.WM_LBUTTONDOWN, 100, 100),
                              (hidden.WM_MOUSEMOVE, 200, 180), (hidden.WM_MOUSEMOVE, 299, 299),
                              (hidden.WM_LBUTTONUP, 299, 299)):
            USER32.PostMessageW(window, message, 0, x | y << 16)
        file = until("saved area", lambda: saved(folder / "shots"))
        assert len(file) == 1, "Escape saved a screenshot"
        width, height = size(file[0])
        assert abs(width - 200) < 2 and abs(height - 200) < 2, f"the area is {width} by {height}"
    finally:
        run.end()


def check_a_missing_folder_loses_nothing(exe, folder):
    # A drive that isn't there, or can't be made.
    free = next(f"{letter}:/Screenshots" for letter in "QWYXZ" if not Path(f"{letter}:/").exists())
    data = settings(folder, shots=free)
    run = start(exe, folder, data)
    try:
        until("window", run.window)
        assert start(exe, folder, data, "--pick=screen").exited(60)
        until("screenshot in the safe folder", lambda: saved(data / "Rescued screenshots"))
    finally:
        run.end()


def check_quitting_waits_for_the_file(exe, folder):
    data = settings(folder)
    run = start(exe, folder, data)
    try:
        until("window", run.window)
        taken = start(exe, folder, data, "--pick=screen")
        assert taken.exited(60)
        assert start(exe, folder, data, "--pick=quit").exited(60)
        assert run.exited(60), "Quit left the app running"
        assert not (found := saved(folder / "shots")) or size(found[0]) == (WIDTH, HEIGHT)
        assert found, "the screenshot was lost"
    finally:
        run.end()


def check_window_and_copies(exe, folder):
    data = settings(folder)
    first = start(exe, folder, data)
    try:
        window = until("window", first.window)
        until("minimized window", lambda: minimized(window))
        assert start(exe, folder, data).exited(60), "a second start keeps running"
        until("restored window", lambda: not USER32.IsIconic(window))
        # What a click on its taskbar button sends.
        USER32.PostMessageW(window, hidden.WM_SYSCOMMAND, hidden.SC_MINIMIZE, 0)
        until("window minimized from the taskbar", lambda: USER32.IsIconic(window))
        assert start(exe, folder, data).exited(60)
        until("window restored again", lambda: not USER32.IsIconic(window))
        # Closing keeps it running, and a second start brings the window back.
        USER32.PostMessageW(window, hidden.WM_CLOSE, 0, 0)
        until("closed window", lambda: not first.window())
        assert not first.exited(1), "closing ended the app, though it closes to the tray"
        # From the tray, a screenshot doesn't open it.
        assert start(exe, folder, data, "--pick=screen").exited(60)
        until("screenshot from the tray", lambda: saved(folder / "shots"))
        assert not first.window(), "a screenshot opened the window"
        assert start(exe, folder, data).exited(60)
        until("window after a second start", first.window)
    finally:
        first.end()


def check_close_ends(exe, folder):
    run = start(exe, folder, settings(folder, closeToTray=False))
    try:
        USER32.PostMessageW(until("window", run.window), hidden.WM_CLOSE, 0, 0)
        assert run.exited(60), "closing leaves the app running, though it doesn't close to the tray"
    finally:
        run.end()


def check_sign_in(exe, folder):
    data = settings(folder)
    run = start(exe, folder, data, "--hidden")
    try:
        assert not run.exited(3), "the app ended when it started at sign-in"
        # Windows of a desktop without a taskbar can't hold a tray icon, so it may wait minimized there.
        window = run.window()
        assert window is None or USER32.IsIconic(window), "starting at sign-in opened the window"
        assert start(exe, folder, data).exited(60)
        window = until("window after a second start", run.window)
        until("restored window", lambda: not USER32.IsIconic(window))
    finally:
        run.end()


def check_quit(exe, folder):
    data = settings(folder)
    assert start(exe, folder, data, "--pick=quit").exited(60), "Quit started the app when none was running"
    run = start(exe, folder, data, "--pick=settings")
    try:
        until("window", run.window)
        # Rune starts the app again for a pick it's still handling when the app quits, so let that one finish.
        time.sleep(2)
        assert start(exe, folder, data, "--pick=quit").exited(60)
        assert run.exited(60), "Quit left the app running"
        # With none running, this start is the one that stays; a copy that came back would take it and let it end.
        after = start(exe, folder, data)
        back = after.exited(3)
        after.end()
        assert not back, "the app came back after Quit"
    finally:
        run.end()


def check_tray_menu(exe, folder):
    """A right click on the tray icon opens the app's own menu; Esc or losing the focus closes it, and its last row
    quits."""
    run = start(exe, folder, settings(folder))

    def menu():
        return run.window("tray-menu")

    try:
        USER32.PostMessageW(until("window", run.window), hidden.WM_CLOSE, 0, 0)
        until("closed window", lambda: not run.window())
        run.right_click_tray()
        USER32.PostMessageW(until("tray menu", menu), hidden.WM_KEYDOWN, hidden.VK_ESCAPE, 0)
        until("tray menu closed by Esc", lambda: not menu())
        assert not run.window(), "opening the tray menu opened the window"
        run.right_click_tray()
        window = until("tray menu again", menu)
        # What a click elsewhere sends; windows on a hidden desktop never get the focus themselves.
        for message, on in ((hidden.WM_NCACTIVATE, 1), (hidden.WM_SETFOCUS, 0), (hidden.WM_NCACTIVATE, 0),
                            (hidden.WM_KILLFOCUS, 0)):
            USER32.PostMessageW(window, message, on, 0)
        until("tray menu closed by losing the focus", lambda: not menu())
        run.right_click_tray()
        window = until("tray menu a third time", menu)
        time.sleep(0.3)
        # Quit is the last row: its middle is this far above the shadow's room.
        press(window, hidden.client(window)[0] / 2, -44)
        assert run.exited(60), "Quit in the tray menu left the app running"
    finally:
        run.end()


# ── Main ──────────────────────────────────
def attempt(check):
    """Runs one check; what's wrong, or nothing."""
    try:
        with tempfile.TemporaryDirectory(prefix="broshot-smoke-", ignore_cleanup_errors=True) as folder:
            check(exe, Path(folder))
    except AssertionError as error:
        return f"{check.__name__}: {error}"


exe = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else program("broshot")
CHECKS = [check_a_screenshot_is_saved_and_read, check_an_area_is_selected, check_a_missing_folder_loses_nothing,
          check_quitting_waits_for_the_file, check_window_and_copies, check_close_ends, check_sign_in, check_quit,
          check_tray_menu]
began = time.monotonic()
# Each has a data folder and so a copy of its own, which lets a few run side by side.
with ThreadPoolExecutor(max(2, (os.cpu_count() or 4) // 4)) as pool:
    failures = [failure for failure in pool.map(attempt, CHECKS) if failure]
print(*failures, sep="\n", end="\n" if failures else "")
print(f"smoke: {len(CHECKS) - len(failures)} of {len(CHECKS)} checks passed in {time.monotonic() - began:.0f} s")
sys.exit(1 if failures else 0)
