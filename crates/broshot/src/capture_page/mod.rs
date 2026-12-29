//! Capture page: a big button for each way to take a screenshot, the usual one filled; under them the card that says where
//! it goes and what else happens, and the last ones.

mod after;

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, col, el, row};
use iro_ui::style::Look;
use iro_ui::{Button, Kbd, Size, Variant, icons};

use crate::app::{self, App, View};
use crate::capture::{Kind, caps};
use crate::parts::press::{self, Face};
use crate::parts::room::tiles;
use crate::parts::{kinds, tile};
use crate::shell::page;
use crate::theme::{color, heading, hint, px, title, toned, words};
use crate::{hotkeys, motion, viewer};

// ── Constants ─────────────────────────────
/// How wide a tile and a button for a capture are at least, in points.
const TILE: f32 = 150.0;
const BUTTON: f32 = 190.0;

// ── Private helpers ───────────────────────
/// The keys of a way's first hotkey, short; on a filled button in its color.
fn keys(s: &App, look: &Look, kind: Kind, filled: bool) -> El {
    let within = &toned(look, if filled { "--iro-on-accent" } else { "--iro-fg" });
    let short = |key: String| if key == "Print Screen" { "PrtSc".into() } else { key };
    let keys = kind.of(&s.settings.hotkeys).first().map(|keys| caps(keys)).unwrap_or_default();
    let name = keys.join("+");
    let keys = keys.into_iter().map(|key| Kbd::new(short(key)).on_fill(filled).build(within));
    motion::swap(look, name, row().gap(px(look, "--iro-space-1")).items_center().children(keys))
}

fn way(s: &App, look: &Look, kind: Kind) -> El {
    let space = px(look, "--iro-space-4");
    let filled = kind == Kind::Area;
    let (tone, quiet) = if filled { ("--iro-on-accent", "--iro-on-accent") } else { ("--iro-fg", "--iro-fg-2") };
    let about = kinds::about(kind, s.settings.capture.all_screens);
    let top = row().w_full().items_start().child(kinds::glyph(&toned(look, tone), kind, 24.0));
    let top = top.child(el().grow(1.0)).child(keys(s, look, kind, filled));
    let name = title(look, kind.name()).color(color(look, tone));
    let text = col().w_full().gap(2.0).child(name).child(words(look, about, "--iro-text-sm", quiet).wrap());
    let inside = col().w_full().h_full().px(space).py(space).gap(space).child(top).child(text);
    let radius = px(look, "--iro-radius-xl");
    let face = if filled {
        // As the look's primary button.
        let over = "color-mix(in oklab, var(--iro-accent) 86%, var(--iro-bg))";
        Face { radius, fill: "var(--iro-accent)", over, edge: None }
    } else {
        let over = "var(--iro-field-hover)";
        Face { radius, fill: "var(--iro-surface-2)", over, edge: Some("--iro-line-strong") }
    };
    let label = format!("{}: {about}", kind.name());
    press::button(look, format!("take-{}", kind.word()), label, face, inside, move |s, tx| app::take(s, kind, tx))
}

/// The last screenshots, one line of them, with the way to all of them.
fn latest(s: &App, look: &Look, gap: f32) -> Option<El> {
    let columns = s.room.columns(gap * 2.0, page::WIDE, TILE, gap);
    let last = s.library.newest().take(columns);
    let mut cells: Vec<El> = last.map(|entry| tile::build(s, look, entry, viewer::open)).collect();
    if cells.is_empty() {
        return None;
    }
    cells.resize_with(columns, el);
    let small = px(look, "--iro-space-2");
    let all = Button::new("See all").key("see-all").size(Size::Sm).variant(Variant::Ghost);
    // Its words end where the tiles do.
    let all = all.icon_end(&icons::ARROW_RIGHT).on_press(|s: &mut App| app::show(s, View::Library));
    let head = row().w_full().items_center().child(heading(look, "Latest")).child(el().grow(1.0));
    let head = head.child(all.build(look).mr(-small));
    Some(col().w_full().gap(small).child(head).child(tiles(columns, (gap, gap), cells)))
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (gap, small) = (px(look, "--iro-space-4"), px(look, "--iro-space-3"));
    // Two under two in a narrow window, never three and one.
    let columns = if s.room.columns(gap * 2.0, page::WIDE, BUTTON, small) < 4 { 2 } else { 4 };
    let ways = tiles(columns, (small, small), Kind::ALL.map(|kind| way(s, look, kind)).into());
    // It brings its own room, which goes when it does.
    let notice = hotkeys::notice(s, look).map(|notice| col().w_full().pb(gap).child(notice));
    let head = col().w_full().gap(2.0).child(heading(look, "Take a screenshot"));
    let head = head.child(hint(look, "Click one here, or press its keys in any app."));
    let head = col().w_full().child(motion::fold(look, "hotkeys-notice", notice)).child(head);
    let mut parts = vec![col().w_full().gap(small).child(head).child(ways), after::card(s, look, layer)];
    parts.extend(latest(s, look, gap));
    page::scrolling(s, look, View::Capture, page::WIDE, px(look, "--iro-space-5"), parts)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use iro_ui::rune::{Key, KeyEvent};

    use crate::fake::{self, focused, window};

    #[test]
    fn tab_reaches_everything_on_the_page() {
        let mut rt = window(fake::app());
        let mut reached = HashSet::new();
        for _ in 0..40 {
            rt.key(KeyEvent::from(Key::Tab));
            rt.frame(0.02);
            reached.extend(focused(&mut rt));
        }
        let all = ["take-area", "take-window", "take-screen", "take-again", "change-place", "see-all"];
        let missed: Vec<_> = all.iter().filter(|key| !reached.contains(**key)).collect();
        assert!(missed.is_empty(), "Tab never came to {missed:?}, only to {reached:?}");
    }
}
