# ADR-0001: A core, a window and a reading helper, in one workspace

**Status:** Accepted
**Date:** 2026-12-28
**Deciders:** nyaridev

## Context

Broshot takes screenshots, files them by the user's own rules, and finds them again by what's on them. It has to open a
selection at once, never lose a picture, and read text and objects without a server. The owner's other apps are drawn
with Rune and iro-ui, and share a tray icon, one running copy, an installer and signed updates.

## Decision

- **`broshot-core`** holds everything that needs no window: file names, saving, the catalog, search, tags, marks on a
  picture, and what's made of Mirage's answers. All of it is tested without a screen.
- **`broshot`** is the app: capture, the window, the tray, updates.
- **`broshot-mirage`** is a small program that loads the engine and answers one question at a time
  ([ADR-0003](0003-reading-with-mirage.md)).
- **One workspace, one lockfile.** PrepKit keeps its window apart so that its command line builds without Rune. Broshot
  has no command line.
- **Files stay ordinary files.** The catalog, a SQLite file in the app's data folder, is made from them
  ([ADR-0004](0004-files-first-catalog-second.md)).
- **Nothing slow runs on the window's thread.** Disk, network and pictures go through `Jobs`. Windows drawn on made-up
  data have none, so pictures of them and tests never touch the disk.
- **Windows only.** Capture, the clipboard, hotkeys and the installer are written for Windows. The core builds anywhere.

## Options considered

- **Tauri with a web view:** the selection would wait for a browser to draw a 4K picture. Rune draws the window, and
  the selection uses neither ([ADR-0002](0002-capture-on-its-own-thread.md)).
- **One crate:** the engine's helper must not carry the window, and the core's tests would build Rune.

## Consequences

- Any state of the window renders to a picture without opening it (`crates/broshot/src/fake.rs`).
- Rune has no releases yet: a fix in it arrives with an iro-ui update.
