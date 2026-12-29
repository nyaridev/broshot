//! After: the card under the buttons, in two lines: where a screenshot is saved, and what else happens to it.

// ── Imports ───────────────────────────────
use std::path::Path;

use broshot_core::settings::After;
use iro_ui::rune::{El, col, el, row};
use iro_ui::style::Look;
use iro_ui::{Checkbox, IconButton, Panel, SelectOption, icons, tooltip};

use crate::app::App;
use crate::parts::fields;
use crate::presets::{self, Goes};
use crate::theme::{color, hint, px, title, unhovered};
use crate::{format, motion};

// ── Constants ─────────────────────────────
/// What the list offers beside the places.
const ASK: &str = "ask";
const NO: &str = "no";
const NEW: &str = "new";
/// The room for the names of the lines, so what they're about starts at one edge.
const NAMES: f32 = 96.0;
const LIST: f32 = 240.0;

/// What can happen besides saving: its name, what it's good for, and where the settings keep it.
type Extra = (&'static str, &'static str, fn(&mut After) -> &mut bool);
const COPY: Extra = ("Copy the picture", "To paste it somewhere", |after| &mut after.copy);
const COPY_TEXT: Extra = ("Copy the text in it", "Mirage reads it on this PC", |after| &mut after.copy_text);
const EDIT: Extra = ("Open it in the editor", "To crop it, draw on it or blur something", |after| &mut after.edit);

// ── Private helpers ───────────────────────
/// The end of a path, which tells folders apart: "Pictures\Broshot".
fn short(path: &Path) -> String {
    let names: Vec<_> = path.iter().map(|name| name.to_string_lossy()).collect();
    format::path(Path::new(&names[names.len().saturating_sub(2)..].join("\\")))
}

fn choose(s: &mut App, picked: &str) {
    let after = &mut s.settings.capture.after;
    match picked {
        // It's for the next screenshot, and its dialog is open.
        NEW => {
            (after.save, after.choose) = (true, false);
            s.settings.preset = presets::add(s);
        }
        NO => after.save = false,
        ASK => (after.save, after.choose) = (true, true),
        id => {
            (after.save, after.choose) = (true, false);
            s.settings.preset = id.parse().unwrap_or(s.settings.preset);
        }
    }
}

/// The list to pick where screenshots go, with a pencil that changes the place that's picked.
fn save_to(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let places = &s.settings.presets;
    let place = |one: &broshot_core::settings::Preset| {
        SelectOption::new(one.id.to_string(), &one.name).icon(&icons::FOLDER).hint(one.format.name())
    };
    let mut options: Vec<SelectOption> = places.iter().map(place).collect();
    if places.len() > 1 {
        options.push(SelectOption::new(ASK, "Ask each time").icon(&icons::HELP));
    }
    options.push(SelectOption::new(NO, "Don't save").icon(&icons::BAN));
    options.push(SelectOption::new(NEW, "New…").icon(&icons::PLUS));
    let (now, picked) = match presets::goes(s) {
        Goes::To(id) => (id.to_string(), Some(id)),
        Goes::Asks => (ASK.into(), None),
        Goes::Nowhere => (NO.into(), None),
    };
    let list = fields::select(s, "save-to", &options, &now, choose).label("Save to").width(LIST);
    let edit = IconButton::new(&icons::PENCIL, format!("Change {}", s.settings.picked().name)).key("change-place");
    let edit = edit.disabled(picked.is_none()).on_press(move |s: &mut App| s.presets.editing = picked);
    row().gap(px(look, "--iro-space-2")).items_center().child(list.build(look, layer)).child(edit.build(look))
}

/// What the choice above comes to: the folder and the kind of file.
fn place(s: &App, look: &Look) -> El {
    let goes = presets::goes(s);
    let line = match goes {
        Goes::Nowhere => hint(look, "It isn't kept in a folder."),
        Goes::Asks => hint(look, "You pick a place after each screenshot."),
        Goes::To(_) => {
            let preset = s.settings.in_use();
            let line = hint(look, format!("{}, as {}", short(&preset.folder), preset.format.name()));
            tooltip(line, format::path(&preset.folder))
        }
    };
    motion::swap(look, format!("place-{goes:?}"), line)
}

/// With nothing else on, a screenshot is copied: it would be gone otherwise (`shots`).
fn copies_anyway(s: &App) -> bool {
    let After { save, edit, copy_text, .. } = s.settings.capture.after;
    !save && !edit && !(copy_text && s.settings.mirage.on)
}

/// A box to tick; `why` says what keeps it as it is.
fn tick(s: &App, look: &Look, (label, about, at): Extra, on: bool, why: Option<&str>) -> El {
    let mut now = s.settings.capture.after;
    let on = on || (*at(&mut now) && why.is_none());
    let flip = move |s: &mut App| {
        let on = at(&mut s.settings.capture.after);
        *on = !*on;
    };
    let tick = Checkbox::new(on).key(format!("also-{label}")).label(label).disabled(why.is_some());
    tooltip(tick.on_toggle(flip).build(look), why.unwrap_or(about))
}

/// One of the card's lines: its name, then what it's set to.
fn line(look: &Look, name: &str, control: El) -> El {
    let line = row().w_full().gap(px(look, "--iro-space-3")).items_center();
    line.child(title(look, name).w(NAMES)).child(control.grow(1.0).min_w(0.0))
}

// ── Public API ────────────────────────────
pub fn card(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let space = |n: u8| px(look, &format!("--iro-space-{n}"));
    let goes = row().flex_wrap().gaps(space(2), space(4)).items_center();
    let goes = goes.child(save_to(s, look, layer)).child(place(s, look));
    let forced = copies_anyway(s);
    let ticks = [
        tick(s, look, COPY, forced, forced.then_some("Always on while nothing else keeps the screenshot")),
        tick(s, look, COPY_TEXT, false, (!s.settings.mirage.on).then_some("Turn on reading in Settings first")),
        tick(s, look, EDIT, false, None),
    ];
    let ticks = row().flex_wrap().gaps(space(3), space(5)).items_center().children(ticks);
    let rule = el().w_full().h(1.0).fill(color(look, "--iro-line"));
    let inside = col().w_full().gap(space(4)).px(space(2)).py(space(2));
    let inside = inside.child(line(look, "Save to", goes)).child(rule).child(line(look, "Then also", ticks));
    unhovered(Panel::new().build(look, |_| inside).w_full())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn one_list_says_where_screenshots_go_or_that_they_dont() {
        let mut s = fake::app();
        choose(&mut s, "2");
        assert_eq!((presets::goes(&s), s.settings.preset), (Goes::To(2), 2));
        choose(&mut s, ASK);
        assert_eq!(presets::goes(&s), Goes::Asks);
        choose(&mut s, NO);
        assert_eq!(presets::goes(&s), Goes::Nowhere);
        // Back to a place, which is asked for no more.
        choose(&mut s, "1");
        assert_eq!(presets::goes(&s), Goes::To(1));
        choose(&mut s, NO);
        choose(&mut s, NEW);
        assert_eq!((presets::goes(&s), s.presets.editing), (Goes::To(4), Some(4)), "a new one is used at once");
        // With one place there's nothing to ask.
        choose(&mut s, ASK);
        s.settings.presets.truncate(1);
        s.settings.preset = 1;
        assert_eq!(presets::goes(&s), Goes::To(1));
    }

    #[test]
    fn a_screenshot_that_is_kept_nowhere_else_is_copied() {
        let mut s = fake::app();
        s.settings.capture.after = After { save: true, copy: false, copy_text: true, edit: false, choose: false };
        assert!(!copies_anyway(&s));
        choose(&mut s, NO);
        assert!(!copies_anyway(&s), "its text is copied");
        s.settings.mirage.on = false;
        assert!(copies_anyway(&s));
    }
}
