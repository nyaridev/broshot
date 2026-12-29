# ADR-0003: Mirage reads screenshots, in a program of its own

**Status:** Accepted
**Date:** 2026-12-28
**Deciders:** nyaridev

## Context

A screenshot should be found by its text and by what's on it. The owner chose
[Mirage](https://huggingface.co/Cactus-Compute/mirage), a 21.6 MB model that finds text, objects, a description and a
scene on the user's PC, and ruled out Windows' own text recognition, as a fallback too.

Mirage was made for photos of about a megapixel. A 4K screenshot is eight times that, with small text.

## Decision

- **A helper program,** `broshot-mirage.exe`, loads the engine and answers over its input and output. The engine is
  foreign C++: when it crashes, or takes longer than a minute, the helper ends and the next picture starts a new one. The
  app and the file, saved long before, never notice. A picture that failed twice is left alone until "Read again".
- **It runs after the file is saved,** at low priority, one picture at a time, and ends after a minute without work.
- **Only new screenshots are read by themselves.** Older ones in a folder wait for "Read … more", as thousands of them take
  hours.
- **A picture is read whole once, for objects, scene and description, and in pieces for text.** Pieces are at most 1104
  pixels on a side and share 130, more than a line of text is high, so each line is whole in one of them. Empty pieces
  are skipped. Text that two pieces saw is kept once, by where it is.
- **The open screenshot shows what's read so far,** after the first look and after each piece, and is read before the others
  that wait. A line that reaches into a piece still to come is held back until that one is read: it may be cut off there,
  and would change or be there twice. The catalog keeps only a finished reading. "Copy text" waits for the end.
- **`dense_text` is on for the pieces,** and text surer than 0.3 is kept, an object surer than 0.4.
- **Tags leave out vague objects** ("text", "button", "screen"), which are on every screenshot.
- **Four threads:** 3.4 s where one takes 10 s. More are hardly faster and use much more processor time.
- **Two helpers side by side while somebody waits:** for the screenshot that's open, or for text that goes to the clipboard.
  Each reads a piece of its own, which more threads in one helper can't do. What nobody waits for has one, and so has a PC
  with fewer than eight threads.

## Measured

Pictures of real app layouts with known text, by `cargo run -p broshot-mirage --example score`. "Found" is a search for
each word, which forgives accents and small slips.

| Picture | Time | Words exactly right | Without accents | Found | Of what it read, right |
|---|---|---|---|---|---|
| Chat, 1280 × 720 | 1.1 s | 98 % | 98 % | 100 % | 98 % |
| Code, 1920 × 1080 | 5.4 s | 92 % | 94 % | 98 % | 97 % |
| Polish, 1920 × 1080 | 3.0 s | 53 % | 89 % | 98 % | 90 % |

**The first text of an open screenshot,** on other made-up pictures, with a render and a game editor open beside it:

| Picture | Objects and description | First text | All of it |
|---|---|---|---|
| Chat, 1280 × 720, 2 pieces | 0.9–1.1 s | 4.7–4.8 s | 6.4–7.1 s |
| Code, 1920 × 1080, text in 1 piece | 1.0 s | with all of it | 5.2–5.9 s |
| Desktop, 3840 × 2160, 12 pieces | 0.7–0.8 s | 2.4–2.5 s | 19–21 s |

**Pages full of text,** by the same example with one and with two helpers. Both read the same words:

| Picture | One helper | Two |
|---|---|---|
| Page, 1920 × 1080, 40 full lines | 10.3 s | 4.7 s |
| Page, 1280 × 720, 27 full lines | 2.4 s | 1.5 s |

- **Objects, scene and description** take 0.35–0.5 s. On photos and drawings they name simple things ("red triangle",
  "sky"). On screenshots of apps they mostly say "text" or "button", and a description like "White screen with black text
  blocks".
- **Memory:** about 105 MB for each helper while it reads, none a minute later. Loading takes 21 ms.

**Polish:** the model reads most words but often drops the accents ("ł" as "t" or "l"). Naming the language, giving it
keywords and enlarging the picture changed nothing. Larger pieces and `dense_text` helped. So the search takes a word
without accents, and with one wrong letter, as found.

## Options considered

- **Flatter pieces, for text sooner:** at 560 pixels high the first lines came 0.2 to 1.8 s sooner and the last ones 0.9 to
  3.1 s later, as each look at a piece costs a second or more. It read equally well.
- **Text from within a piece:** the engine's `cactus_describe` only answers when it's done.
- **The engine inside the app:** a crash in it would take the window down with every screenshot not yet saved.
- **Changing the size of the picture to what Mirage was made for:** small text is gone.

## Consequences

- Copied Polish text needs its accents checked.
- A new engine or model means new addresses and sums in `scripts/get-engine.py`, and these scores again.
