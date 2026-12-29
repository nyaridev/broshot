# Broshot

- Broshot takes screenshots on Windows 10 and 11: an area, a window, the full screen, or the last area again.
- It saves them where you want, with a subfolder for each year, month or app if you like.
- It finds them again by the text and the objects in them, without sending anything off your PC.
- An editor crops, draws, writes and blurs, with arrows and shapes, empty or filled. The original stays unless you
  replace it.

For example, press **Print Screen** and drag over an invoice in Firefox. With the name `{year}/{month}/{app}_{time}`, the
file is `2026/12/Firefox_14-05-09.png` in your folder. A few seconds later a search for `faktura` finds it, and so does
`lodz` for a page that says "Łódź".

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/library-dark.png" />
    <img src="docs/assets/library-light.png" width="100%" alt="The library: screenshots with search, apps, tags and dates over them" />
  </picture>
</p>

## Install

There's no release yet. To build the installer:

1. Install [Rust](https://rustup.rs), [Python](https://www.python.org) and [NSIS](https://nsis.sourceforge.io).
2. Run `build.bat`. The first time it gets the reading engine and its model, about 30 MB.
3. Run `release\Broshot-<version>-setup.exe`. It installs for you only, without asking for an administrator. It has no
   Windows certificate, so SmartScreen may warn: **More info**, then **Run anyway**.

## Use

1. At the first start, choose a folder for your screenshots, or **Don't save them** to only have them on the clipboard.
   You can change it later on the **Capture** page; the library goes on showing the folder before.
2. Press a hotkey: Print Screen for an area, with Alt for a window, with Ctrl for the full screen, with Shift for the last
   area. In **Settings**, click a hotkey and press the new keys, or choose **Add another**. If another app has them, such
   as Greenshot, Broshot says so and offers free ones.
3. In the selection, drag with the mouse, fine-tune with the arrow keys, and cancel with Escape.
4. A small card says where the picture went. On the **Capture** page, tick what happens to the next one: **Save to** a
   place, **Add to clipboard**, **Add its text to clipboard**, or **Open in the editor**.
5. In the editor, pick what to draw above the picture. Shift makes a shape as wide as it's high.

**Places to save** each have a folder, a file name, and a file type (PNG, JPG or WebP) with its quality. Pick one under
**Save to**, or **Ask each time**; the pencil changes it, and **New…** adds one. Names and subfolders are picked from a list; **Custom…** lets you write your own, where a `/` makes a subfolder.

**When a folder is missing or full,** the screenshot goes to a safe folder in Broshot's own data, and Broshot says so.

**Reading** is done by [Mirage](https://huggingface.co/Cactus-Compute/mirage), a small model that comes with Broshot.
It's good at clear text. Polish letters like ł and ó often come out as plain ones: a search finds them anyway, but check
text you copy. Objects work best on photos; an app's window is mostly "text" to it. A screenshot you open while it's read
shows its text as it comes. You can turn the reading off in **Settings**, under **Search**.

**Your files stay ordinary files.** Move, rename or delete them as you like. Only tags you add or remove by hand live in
Broshot alone.

## Develop

1. Run `start-dev.bat`. `start-dev.bat sample` runs it on made-up screenshots, in a folder of its own.
2. Run `python -B scripts/check.py` before you call a change done. It also needs Node 22.

More is in [AGENTS.md](AGENTS.md) and [docs/adr](docs/adr).

<sub>[MIT](LICENSE). Text and objects by the [Cactus](https://huggingface.co/Cactus-Compute/cactus) engine and the Mirage
model, both under the [Apache License 2.0](engine/LICENSE-Cactus.txt).</sub>
