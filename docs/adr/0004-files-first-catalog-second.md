# ADR-0004: Files first, the catalog second

**Status:** Accepted
**Date:** 2026-12-28
**Deciders:** nyaridev

## Context

The library shows every screenshot in the user's folders and searches their text, objects, tags, app and date. Users move,
rename and delete files with other programs, and may drop Broshot one day.

## Decision

- **A screenshot is a normal PNG, JPG or WebP** where the preset says. It's written whole under another name first, then
  renamed, and never over another file.
- **The app and window title go with the file,** in an NTFS stream called `broshot`. It survives a move or rename on
  NTFS, and is lost on other file systems, in archives and in most uploads.
- **The catalog** (`library.db`, SQLite) holds what's known of each file. A look through the folders brings it up to date:
  at the start, whenever the window comes to the front, and on "Look again".
- **Search runs in memory.** The words of all screenshots are loaded once. Accents, case and a small slip in longer words
  are forgiven; those matches come after the exact ones, under "Close matches".
- **A file that's gone is only marked.** Tags come back with a drive that was unplugged.
- **A screenshot that can't be saved** where it belongs goes to `Rescued screenshots` in the app's data folder, and the app
  says so. If that fails too it stays in memory, with a notice, and quitting asks first.

## What a new catalog loses

Everything is found and read again from the files, except **tags added or removed by hand**. Settings says so, by the
folders. Writing them into the files was left out: it would change the user's pictures.

## Measured

On 10,000 real files: 3 seconds until all are listed the first time, half a second after that. A search takes 18–47 ms.
The app then uses 171 MB and no processor time while idle.

## Options considered

- **SQLite's full-text search:** it doesn't forgive a wrong letter, and only some accents ("ł" isn't "l" to it).
- **Watching the folders:** misses changes while the app isn't running, so the look is needed anyway.
- **A sidecar file beside each picture:** clutters the user's folders.
