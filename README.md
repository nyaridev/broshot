<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/banner-dark.png" />
    <img src="assets/brand/banner-light.png" width="100%" alt="Broshot: take a screenshot, find it again by what's in it" />
  </picture>
</p>

<p align="center">
  <a href="https://github.com/nyaridev/broshot/releases/latest"><b>Download</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#use">Use</a> ·
  <a href="#good-to-know">Good to know</a> ·
  <a href="#develop">Develop</a>
</p>

- Broshot is a desktop app for Windows 10 and 11 that takes screenshots of an area, a window or the full screen.
- It names and sorts them the way you want, such as a folder for each month or app.
- It reads the text and objects in each one, so you can search for them. Nothing leaves your PC.
- An editor crops, draws, writes and blurs.

For example, press **Print Screen** and drag over an invoice in Firefox. With the name `{year}/{month}/{app}_{time}`, it's
saved as `2026/12/Firefox_14-05-09.png`. A few seconds later, a search for `invoice` finds it.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/library-dark.png" />
    <img src="docs/assets/library-light.png" width="100%" alt="The library: screenshots with search, apps, tags and dates over them" />
  </picture>
</p>

## Install

1. Download `Broshot-<version>-setup.exe` from the [latest release](https://github.com/nyaridev/broshot/releases/latest).
2. Run it. It installs for you only, without asking for an administrator. It isn't signed by Microsoft, so Windows may warn:
   choose **More info**, then **Run anyway**.

Broshot looks for updates at start and every six hours, unless you turn that off, and installs one only when you click.

## Use

1. At the first start, choose a folder for your screenshots, or **Don't save them** to only copy them.
2. Press a hotkey:

   | Keys | Takes |
   | --- | --- |
   | **Print Screen** | An area |
   | **Alt + Print Screen** | A window |
   | **Ctrl + Print Screen** | The full screen |
   | **Shift + Print Screen** | The last area again |

3. For an area, drag with the mouse and fine-tune with the arrow keys. **Escape** cancels.
4. A small card says where the screenshot went.

**To change what happens to a screenshot,** open the **Capture** page and tick what you want: **Save to** a place, **Add to
clipboard**, **Add its text to clipboard** or **Open in the editor**.

**To save in more than one place,** choose **New…** under **Save to**. Each place has its own folder, file name and type: PNG,
JPG or WebP. **Ask each time** lets you pick one for every screenshot.

**To change a hotkey,** open **Settings**, click it and press the new keys. If another app already uses them, Broshot says so
and offers free ones.

## Good to know

- **A screenshot isn't lost when its folder is missing or full.** Broshot keeps it in a safe folder and tells you.
- **Your files stay ordinary files.** Move, rename or delete them as you like. Only tags you add or remove by hand live in
  Broshot alone.
- **Check text you copy.** Letters like ł and ó often come out as l and o. A search finds them either way.
- **Objects work best on photos.** In a picture of an app's window, Broshot mostly sees text.
- **You can turn the reading off** in **Settings**, under **Search**.

## Develop

1. Install [Rust](https://rustup.rs) and [Python](https://www.python.org).
2. Run `start-dev.bat` to build and open the app. `start-dev.bat sample` opens it on made-up screenshots, in a folder of its
   own.

| Command | What |
| --- | --- |
| `python -B scripts/check.py` | Lint and every test. Also needs Node 22 |
| `build.bat` | The installer, in `release\`. Needs [NSIS](https://nsis.sourceforge.io) |

More is in [AGENTS.md](AGENTS.md) and the [decisions](docs/adr).

## License

[MIT](LICENSE). Text and objects are read by [Mirage](https://huggingface.co/Cactus-Compute/mirage) and the
[Cactus](https://huggingface.co/Cactus-Compute/cactus) engine, both under the
[Apache License 2.0](engine/LICENSE-Cactus.txt).
