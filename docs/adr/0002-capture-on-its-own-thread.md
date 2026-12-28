# ADR-0002: Capture has its own thread and draws its own selection

**Status:** Accepted
**Date:** 2026-12-28
**Deciders:** nyaridev

## Context

A hotkey has to freeze the screen before what's on it changes, also while the app is busy, minimized or in the tray. The
selection has to open in under 150 ms over every monitor, at any mix of scales.

## Decision

- **One thread owns it all:** the hotkeys, the frozen picture and the selection's window. The app hears of the result.
- **The selection is a plain Win32 window over all monitors,** and draws its own pixels: the frozen picture, dimmed
  outside the selection, with a magnifier and the size. A drag redraws only what changed.
- **GDI first.** It takes all monitors at once. **Desktop Duplication** takes over for a screen in HDR, which GDI washes
  out, and for one that comes back all black, as some full-screen games do. HDR is brought down to normal colors at the
  brightness Windows shows normal content with.
- **The hotkeys go through `RegisterHotKey`,** which says when another app has one. The app then names the likely one
  (Greenshot) and offers free keys; it never changes the other app. A keyboard hook runs only while the user presses new
  keys in Settings, as Print Screen reaches no window.

## Measured

Two monitors, 4480 × 1440 together, and a made-up 4K one:

| Step | Time |
|---|---|
| Freezing both screens with GDI | 40–51 ms |
| Dimming, then opening the selection on 4K | 26–34 ms |
| From hotkey to selection | about 80 ms |
| Redrawing during a drag | 1.9–2.8 ms |
| Freezing with Desktop Duplication | 137–200 ms |

## Options considered

- **An overlay drawn by Rune:** it shares the app's thread, so a busy window would delay the freeze, and a 4K picture has
  to reach the GPU first.
- **Windows Graphics Capture:** shows a colored frame on Windows 10, and takes longer to start than GDI needs in all.
- **Desktop Duplication for everything:** slower than the 150 ms for two screens.

## Consequences

- HDR and full-screen games are written for and tested on made-up numbers only: `docs/manual-check.md` lists what a person
  with such a screen has to look at. A game that keeps the screen for itself may still minimize when the selection opens.
- Protected video stays black: Windows leaves it out of every capture.
