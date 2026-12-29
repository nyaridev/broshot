//! Rows: a settings card, and one setting on one line of it: its name and what it does, then its control at the end.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, col, row};
use iro_ui::style::Look;
use iro_ui::{Computed, ListItem, Panel, Switch};

use crate::app::App;
use crate::theme::{heading, hint, px, title, unhovered};

/// The room for the names of `named` lines, so what they're about starts at one edge.
const NAMES: f32 = 96.0;

/// A line of a form: its name, then what it's set to. The control carries its own name.
pub fn named(look: &Look, name: &str, control: El) -> El {
    let line = row().w_full().gap(px(look, "--iro-space-3")).items_center();
    line.child(title(look, name).w(NAMES)).child(control.grow(1.0).min_w(0.0))
}

/// A card: its title, which is what the eye finds first, a line on what it's for, a button for all of it, and its rows.
pub fn card(look: &Look, title: &str, line: Option<&str>, action: Option<El>, rows: Vec<El>) -> El {
    let space = px(look, "--iro-space-3");
    let about = line.map(|line| hint(look, line));
    let names = col().grow(1.0).min_w(0.0).gap(2.0).child(heading(look, title)).children(about);
    let head = row().w_full().gap(space).items_center().child(names).children(action);
    // Wider by the rows' own inset, so names start with the title and controls end where the card does.
    let rows = col().mx(-space).mb(-space).children(rows);
    let inside = col().w_full().gap(px(look, "--iro-space-2")).items_stretch().child(head).child(rows);
    unhovered(Panel::new().build(look, |_| inside).w_full())
}

/// A setting with any control; the control carries its own name.
pub fn setting<'a>(first: bool, label: &str, control: impl FnOnce(&Rc<Computed>) -> El + 'a) -> ListItem<'a> {
    let row = ListItem::new(label).actions(control);
    if first { row } else { row.follows(false) }
}

/// A setting that's on or off.
pub fn switch(look: &Look, first: bool, (label, hint): (&str, &str), on: bool, flip: fn(&mut App)) -> El {
    let name = label.to_string();
    let control = move |c: &Rc<Computed>| Switch::new(on).key(name.clone()).aria_label(name).on_toggle(flip).build(c);
    setting(first, label, control).description(hint).build(look)
}

/// Something under a card's rows that isn't one: words, or a line of buttons.
pub fn under(look: &Look, inside: El) -> El {
    let space = px(look, "--iro-space-3");
    row().w_full().flex_wrap().gap(px(look, "--iro-space-2")).items_center().px(space).pb(space).child(inside)
}
