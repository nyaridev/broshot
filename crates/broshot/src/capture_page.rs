//! Capture page: a button for each way to take a screenshot, the presets that save it, what happens after it, and the last
//! ones.

// ── Imports ───────────────────────────────
use broshot_core::settings::After;
use iro_ui::rune::{El, Icon, Tx, col, el, icon, row};
use iro_ui::style::Look;
use iro_ui::{Panel, headless, icons};

use crate::app::{self, App, View};
use crate::capture::Kind;
use crate::parts::fields::{self, Toggle};
use crate::parts::kinds::icon_of;
use crate::parts::room::tiles;
use crate::parts::tile;
use crate::shell::page;
use crate::theme::{color, px, words};
use crate::{hotkeys, presets, viewer};

// ── Constants ─────────────────────────────
/// What a capture can do after it: its name, icon and what it is, and where the settings keep it.
type Choice = (&'static str, &'static Icon, &'static str, fn(&mut After) -> &mut bool);
const AFTER: [Choice; 5] = [
    ("Save", &icons::SAVE, "Save it with the preset", |after| &mut after.save),
    ("Copy picture", &icons::COPY, "Copy the screenshot", |after| &mut after.copy),
    ("Copy text", &icons::TYPE, "Copy the text Mirage finds in it", |after| &mut after.copy_text),
    ("Open editor", &icons::PENCIL, "Open it in the editor", |after| &mut after.edit),
    ("Ask for a preset", &icons::LIST_CHECKS, "Ask which preset saves it", |after| &mut after.choose),
];
/// How wide a tile and a button for a capture are at least, in points.
const TILE: f32 = 150.0;
const BUTTON: f32 = 190.0;

// ── Private helpers ───────────────────────
fn way(s: &App, look: &Look, kind: Kind) -> El {
    let space = |n: u8| px(look, &format!("--iro-space-{n}"));
    let name = words(look, kind.name(), "--iro-text-sm", "--iro-fg").truncate();
    let inside = row()
        .w_full()
        .items_center()
        .gap(space(2))
        .child(icon(icon_of(kind), 18.0).color(color(look, "--iro-fg-2")))
        .child(col().grow(1.0).min_w(0.0).child(name))
        .children(hotkeys::keycaps(s, look, kind));
    let over = color(look, "--iro-surface-2");
    let panel = Panel::new().build(look, |_| inside).w_full().px(space(3)).py(space(2)).hover_fill(over);
    let panel = panel.focus_ring(2.0, 2.0, color(look, "--iro-focus")).key(format!("take-{}", kind.word()));
    let press = headless::Button::new(panel).label(format!("Take a screenshot: {}", kind.name()));
    press.on_press(move |s: &mut App, tx: &mut Tx| app::take(s, kind, tx)).build()
}

fn after(s: &App, look: &Look) -> El {
    let mut now = s.settings.capture.after;
    let choices = AFTER.map(|(label, icon, about, at)| {
        let off = label == "Copy text" && !s.settings.mirage.on;
        let about = if off { "Turn Mirage on in Settings first" } else { about };
        Toggle { label, icon, about, on: *at(&mut now) && !off }
    });
    let chips = fields::toggles(look, "after", "After a screenshot", choices, |s, label| {
        if let Some((_, _, _, at)) = AFTER.iter().find(|(name, ..)| *name == label) {
            let on = at(&mut s.settings.capture.after);
            *on = !*on;
        }
    });
    let label = words(look, "Afterwards", "--iro-text-sm", "--iro-fg-3");
    row().w_full().gap(px(look, "--iro-space-3")).items_center().child(label).child(chips.shrink().min_w(0.0))
}

/// The last screenshots, one line of them.
fn recent(s: &App, look: &Look, gap: f32) -> Option<El> {
    let columns = s.room.columns(gap * 2.0, page::WIDE, TILE, gap);
    let last = s.library.newest().take(columns);
    let mut cells: Vec<El> = last.map(|entry| tile::build(s, look, entry, viewer::open)).collect();
    if cells.is_empty() {
        return None;
    }
    cells.resize_with(columns, el);
    let label = words(look, "Latest", "--iro-text-sm", "--iro-fg-3");
    Some(col().w_full().gap(gap / 2.0).child(label).child(tiles(columns, (gap, gap), cells)))
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look) -> El {
    let (gap, small) = (px(look, "--iro-space-4"), px(look, "--iro-space-2"));
    // Two under two in a narrow window, never three and one.
    let columns = if s.room.columns(gap * 2.0, page::WIDE, BUTTON, small) < 4 { 2 } else { 4 };
    let ways = tiles(columns, (small, small), Kind::ALL.map(|kind| way(s, look, kind)).into());
    let mut parts: Vec<El> = hotkeys::notice(s, look).into_iter().collect();
    parts.extend([ways, presets::list(s, look), after(s, look)]);
    parts.extend(recent(s, look, gap));
    page::scrolling(s, look, View::Capture, page::WIDE, parts)
}
