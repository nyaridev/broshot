# AGENTS.md — Broshot

Guide for AI agents working in this repo. It covers only what's specific here.

## What this is

A Windows app that takes screenshots, saves them by the user's own rules, marks them up, and finds them again by the text
and objects in them. Mirage reads them on the user's PC. Why it's built this way: `docs/adr/`.

## Commands

| Command | What |
|---|---|
| `python scripts/get-engine.py` | Gets the engine and the model into `engine/`, once. Without them everything runs but the reading |
| `python -B scripts/check.py` | Format, lint and every test; must pass before a task is done |
| `cargo build -p broshot -p broshot-mirage`, then `python -B scripts/smoke.py` | The real app on a hidden desktop. Run it after a change to `main.rs`, `capture/`, `system/`, saving, or how the window opens and closes |
| `python -B scripts/snap.py <folder> [scene…] [--size 680x520] [--window card]` | Pictures of the window on made-up data, from that build; the scenes are in `crates/broshot/src/fake.rs` |
| `start-dev.bat sample` | The app beside any other copy, on a folder of its own with made-up screenshots |
| `cargo run --release -p broshot-mirage --example score -- <folder>` | How well Mirage reads pictures whose text is known |
| `build.bat` | The installer, in `release\` |

`docs/manual-check.md` covers what the tests can't.

## Where new things go

| What | Where |
|---|---|
| Anything that needs no window: names, saving, catalog, search, tags, marks, Mirage's answers | `crates/broshot-core/` |
| A page or a part of the window | `crates/broshot/src/`, one folder or file for each page; shared parts in `parts/` |
| Something outside the window: tray, card, small menus, start with Windows | `crates/broshot/src/system/` |
| The selection, screens and hotkeys | `crates/broshot/src/capture/` |
| What the engine itself is asked | `crates/broshot-mirage/` |
| A setting | `crates/broshot-core/src/settings.rs`, which also repairs a wrong one, with a test |
| A state of the window worth looking at | a scene in `fake.rs`, in light and dark |

## Rules

1. **A screenshot is never lost.** It's saved before anything else happens to it. What can't be saved stays in
   `shots.lost`, and whatever ends or replaces the app goes through `shell/leaving.rs` first.
2. **Never write over a user's file** unless they pressed "Replace original". Deleting goes to the trash, after asking.
3. **Only Mirage reads.** No other text recognition, not even as a fallback, and nothing is sent anywhere.
4. **The engine never runs in the app's process,** and reading never delays a capture or the saving
   (`docs/adr/0003-reading-with-mirage.md`).
5. **Nothing slow on the window's thread.** Disk, network and pictures go through `Jobs` in `app.rs`.
6. **Tests stay off the user's screen:** no window, selection, hotkey or clipboard of theirs. Use scenes, or the hidden
   desktop with `--screen <picture>` and `--data-dir <folder>`. Never open a picture taken of the real screen.
7. **Only tags added or removed by hand live in the catalog alone.** Anything else in it has to be found again from the
   files.
8. **iro-ui's clean style, light and dark.** Every color and size comes from its tokens (`theme.rs`), every control
   from its components. Only the dialog that changes a preset has lighter fields (`sheet.rs`); keep them out of the rest. What marks something on a picture is `theme::MARK`, as the
   look's own black or white can't be seen there.
9. **One long list per window.** This Rune draws wrongly with two virtual lists in one.
10. **Rune's revision is the one iro-ui names.** Change both together in `Cargo.toml`.
11. **The engine and the model are pinned** by address and SHA-256 in `scripts/get-engine.py`, and never committed.

The mark in `assets/brand/` is a stand-in until there's a real one. Replace it with `build/`'s icons together.

## Releasing

A `v*` tag builds a draft release with the installer and its signature. `Cargo.toml` carries the version. The first
release needs the owner's key:

1. The owner runs `node scripts/sign-release.mjs new-key <file outside this repo>`, keeps that file safe, and puts the line
   it prints in `crates/broshot/src/release.rs` in place of `None => None,`.
2. The file's text becomes the repo's `SIGNING_KEY` secret on GitHub.

Losing the key strands every installed copy. Agents never make, read or upload it.
