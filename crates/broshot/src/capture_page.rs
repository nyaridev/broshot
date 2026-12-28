//! Capture page: a button for each way to take a screenshot with its hotkey, what happens after it, and the last ones.

// ── Imports ───────────────────────────────
use broshot_core::settings::{After, LONGEST_DELAY};
use iro_ui::rune::{El, Icon, Tx, col, el, icon, row};
use iro_ui::style::Look;
use iro_ui::{Panel, SelectOption, headless, icons};

use crate::app::{self, App, View};
use crate::capture::Kind;
use crate::parts::fields::{self, Toggle};
use crate::parts::kinds::icon_of;
use crate::parts::room::tiles;
use crate::parts::rows::{card, setting, switch};
use crate::parts::tile;
use crate::shell::page;
use crate::theme::{color, px, title, unhovered, words};
use crate::{hotkeys, viewer};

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
const TILE: f32 = 190.0;

// ── Private helpers ───────────────────────
fn way(s: &App, look: &Look, kind: Kind) -> El {
    let gap = px(look, "--iro-space-2");
    let keys = hotkeys::keycaps(s, look, kind);
    let keys = keys.unwrap_or_else(|| words(look, "No hotkey", "--iro-text-xs", "--iro-fg-3"));
    let inside = col()
        .w_full()
        .items_center()
        .gap(gap)
        .py(px(look, "--iro-space-3"))
        .child(icon(icon_of(kind), 28.0).color(color(look, "--iro-fg")))
        .child(title(look, kind.name()))
        .child(row().h(px(look, "--iro-space-5")).items_center().child(keys));
    // Lifted a little while the pointer is on it, as its press is the page's main thing.
    let over = color(look, "--iro-surface-2");
    let panel = Panel::new().build(look, |_| inside).w_full().hover_fill(over);
    let panel = panel.focus_ring(2.0, 2.0, color(look, "--iro-focus")).key(format!("take-{}", kind.word()));
    let press = headless::Button::new(panel).label(format!("Take a screenshot: {}", kind.name()));
    press.on_press(move |s: &mut App, tx: &mut Tx| app::take(s, kind, tx)).build()
}

fn after(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let mut now = s.settings.capture.after;
    let presets: Vec<SelectOption> = s
        .settings
        .presets
        .iter()
        .map(|preset| SelectOption::new(preset.id.to_string(), preset.name.as_str()))
        .collect();
    let picked = s.settings.preset.to_string();
    let select = fields::select(s, "preset", &presets, &picked, |s, id| {
        if let Ok(id) = id.parse() {
            s.settings.preset = id;
        }
    });
    let select = select.label("Preset").width(200.0).build(look, layer);
    let choices = AFTER.map(|(label, icon, about, at)| {
        let off = label == "Copy text" && !s.settings.mirage.on;
        let about = if off { "Turn Mirage on in Settings first" } else { about };
        Toggle { label, icon, about, count: None, on: *at(&mut now) && !off }
    });
    let chips = fields::toggles(look, "after", "After a screenshot", false, choices, |s, label| {
        if let Some((_, _, _, at)) = AFTER.iter().find(|(name, ..)| *name == label) {
            let on = at(&mut s.settings.capture.after);
            *on = !*on;
        }
    });
    let line = |label: &str, control: El| {
        let label = words(look, label, "--iro-text-sm", "--iro-fg-2").w(110.0);
        row().w_full().gap(px(look, "--iro-space-3")).items_center().child(label).child(control.shrink().min_w(0.0))
    };
    let inside =
        col().w_full().gap(px(look, "--iro-space-3")).child(line("Preset", select)).child(line("Afterwards", chips));
    unhovered(Panel::new().build(look, |_| inside).w_full())
}

fn options(s: &App, look: &Look) -> El {
    let now = &s.settings.capture;
    let delay = setting(true, "Wait before the screenshot", |c| {
        let field = fields::number(s, "delay", "Seconds to wait", now.delay, [0, LONGEST_DELAY], |s, delay| {
            s.settings.capture.delay = delay;
        });
        field.unit("s").build(c).w(fields::NUMBER)
    });
    let delay = delay.description("Time to open a menu that closes when another key is pressed.").build(look);
    let pointer = switch(look, false, ("Include the mouse pointer", "It's drawn where it was."), now.pointer, |s| {
        s.settings.capture.pointer = !s.settings.capture.pointer;
    });
    let all = ("Full screen takes every screen", "Otherwise only the one with the pointer.");
    let all = switch(look, false, all, now.all_screens, |s| {
        s.settings.capture.all_screens = !s.settings.capture.all_screens;
    });
    card(look, &icons::CAMERA, "Taking a screenshot", vec![delay, pointer, all])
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
    Some(col().w_full().gap(gap / 2.0).child(title(look, "Latest")).child(tiles(columns, (gap, gap), cells)))
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let gap = px(look, "--iro-space-4");
    let columns = if s.room.under(700.0) { 2 } else { 4 };
    let ways = tiles(columns, (gap, gap), Kind::ALL.map(|kind| way(s, look, kind)).into());
    let mut parts: Vec<El> = hotkeys::notice(s, look).into_iter().collect();
    parts.extend([ways, after(s, look, layer)]);
    parts.extend(recent(s, look, gap));
    parts.push(options(s, look));
    page::scrolling(s, look, View::Capture, page::WIDE, parts)
}
