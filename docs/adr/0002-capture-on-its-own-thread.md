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
  outside the selection, with a magnifier and the size. A move draws only the parts that changed.
- **It shows its own pictures, one for each frame of the quickest screen,** with the newest place of the mouse. It never
  waits for `WM_PAINT`: Windows sends that only when no input waits, and a mouse that reports 1000 times a second always
  has some, so nothing would show until it rests.
- **It fades in over 140 ms and out over 130 ms,** made by Windows from how solid the window is, so it costs nothing for
  each pixel. A second window with the frozen screen as it was lies under it while it comes. That one also takes its place
  when it ends, so the keyboard and the mouse are free at once and the screenshot is handed over before the fade. With
  animations off in Windows there's none.
- **While it's open its thread goes first** (`THREAD_PRIORITY_TIME_CRITICAL`), Mirage waits before its next piece, and small
  pictures load at low priority.
- **Its thread has no text input** (`ImmDisableIME`). Windows would get that ready each time the selection has the keyboard,
  which held it up, unseen, for 2 seconds from the third one on.
- **Broshot's window stays where it is** when a screenshot is asked for in it, and is left out of the picture
  (`WDA_EXCLUDEFROMCAPTURE`), so nobody waits for it to leave. Only with a delay does it go, as that is for something in
  another app.
- **The card shows as soon as the picture is taken** and says "Saving…" until it's saved.
- **A picked window that another program's window covers draws itself** (`PrintWindow`), as it is at the click. Its own menus
  and dialogs stay on it, from the frozen picture. One that's all to see is taken from the frozen picture, exactly as it was.
  So is one that hangs, gives only black, or that Windows enlarges because it knows nothing of scaling.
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
| Dimming, then opening the selection on 4K | 29–57 ms |
| From hotkey to selection | about 100 ms |
| Freezing with Desktop Duplication | 137–200 ms |

**Keeping up with the mouse,** on made-up screens on a hidden desktop, for a mouse of 1000 Hz and a screen of 165 Hz
(`cargo test --release -p broshot how_the_selection_keeps_up -- --ignored --nocapture`):

| 4K | Pictures shown in a second | Work for each | Longest gap |
|---|---|---|---|
| Before, with `WM_PAINT` | 0–1 while the mouse moves | 3.2–4.5 ms | as long as it moves |
| Idle | 157 | 0.5–1.7 ms | 7 ms |
| Every core taken | 156–159 | 0.3–1.3 ms | 12 ms, 21 ms across two screens |
| Graphics card at 99 % | 159–160 | 0.4–1.7 ms | 8 ms |

A full graphics card doesn't hold up Windows, which gets its turn there first: its frames took 6.0 ms either way. A small
picture drawn by the card itself took up to 26 ms then, instead of 1.4 ms.

## Options considered

- **A selection drawn by the graphics card:** it would wait in one line with the game or the render that fills the card.
- **An overlay drawn by Rune:** it shares the app's thread, so a busy window would delay the freeze, and a 4K picture has
  to reach the GPU first.
- **Windows Graphics Capture:** shows a colored frame on Windows 10, and takes longer to start than GDI needs in all.
- **Desktop Duplication for everything:** slower than the 150 ms for two screens.

## Consequences

- HDR and full-screen games are written for and tested on made-up numbers only: `docs/manual-check.md` lists what a person
  with such a screen has to look at. A game that keeps the screen for itself may still minimize when the selection opens.
- A covered window that's taken from the screen after all has what covers it on the picture.
- Protected video stays black: Windows leaves it out of every capture.
