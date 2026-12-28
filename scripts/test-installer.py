"""Tries the Windows installer: installs, updates and uninstalls stand-ins under a name, id and folders of its own, so an
installed Broshot and the Start menu stay as they are. Nothing shows. It needs NSIS; build.bat runs it.

Usage: python -B scripts/test-installer.py <makensis.exe>
"""

import os
import subprocess
import sys
import tempfile
import winreg
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAME = f"BroshotInstallerTest{os.getpid()}"
ID = f"com.example.{NAME.lower()}"
UNINSTALL = rf"Software\Microsoft\Windows\CurrentVersion\Uninstall\{ID}"
# Any small program will do for the app: an update starts it, and it ends at once.
STANDIN = Path(os.environ["SystemRoot"]) / "System32/where.exe"
ENGINE = ("cactus.dll", "mirage.cact", "README.txt", "LICENSE-Cactus.txt")


def version():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, UNINSTALL) as opened:
            return winreg.QueryValueEx(opened, "DisplayVersion")[0]
    except FileNotFoundError:
        return None


def build(makensis, folder, number):
    engine = folder / "engine"
    engine.mkdir(exist_ok=True)
    for name in ENGINE:
        (engine / name).write_text(f"{name} of {number}", encoding="utf-8")
    setup = folder / f"setup-{number}.exe"
    names = {"VERSION": number, "NAME": NAME, "ID": ID, "ENTRY": ID, "PROGRAM": STANDIN, "HELPER": STANDIN,
             "ENGINE": engine, "OUTPUT": setup, "MENU": folder / "menu"}
    subprocess.run([makensis, "/V2", "/INPUTCHARSET", "UTF8", *(f"/D{name}={to}" for name, to in names.items()),
                    ROOT / "build/installer.nsi"], check=True)
    return setup


def run(what, command):
    # As one line: NSIS takes the folder after /D= to the end, without quotes.
    code = subprocess.run(command, timeout=60, creationflags=subprocess.CREATE_NO_WINDOW).returncode
    assert code == 0, f"{what} ended with {code & 0xFFFFFFFF:#x}"


def check(makensis, folder):
    home, shortcut = folder / "home", folder / "menu" / f"{NAME}.lnk"
    shortcut.parent.mkdir()
    try:
        for what, number, switch in (("a first install", "1.0.0", ""), ("an update", "1.0.1", "/UPDATE ")):
            run(what, f'"{build(makensis, folder, number)}" /S {switch}/D={home}')
            assert version() == number, f"{what} didn't note its version"
            assert shortcut.exists(), f"{what} made no shortcut"
            assert (home / "LICENSE.txt").exists() and (home / "broshot-mirage.exe").exists(), f"{what} left a file out"
            for name in ENGINE:
                assert (home / "engine" / name).read_text(encoding="utf-8") == f"{name} of {number}", f"{what}: {name}"
        kept = home / "engine/kept.txt"
        kept.write_text("not ours", encoding="utf-8")
        # `_?=` keeps it from going on as a copy of itself, which nothing could wait for.
        run("uninstalling", f'"{home / "uninstall.exe"}" /S _?={home}')
        assert not shortcut.exists(), "uninstalling left the shortcut"
        assert version() is None, "uninstalling left its entry"
        left = sorted(path.name for path in home.rglob("*") if path.is_file())
        # It can't remove itself while nothing waits for it.
        assert left == ["kept.txt"] or left == ["kept.txt", "uninstall.exe"], f"uninstalling left {left}"
    finally:
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, UNINSTALL)
        except FileNotFoundError:
            pass


with tempfile.TemporaryDirectory(prefix="broshot-installer-", ignore_cleanup_errors=True) as made:
    try:
        # Without spaces or short names, which /D= and the comparisons need.
        check(sys.argv[1], Path(made).resolve())
    except AssertionError as error:
        sys.exit(f"installer: {error}")
print("installer: it installs, updates and uninstalls")
