//! After: the card under the buttons, which says what happens to a screenshot: it's saved, and where, added to the clipboard,
//! or opened in the editor. Each is a box to tick, and none has to be.

// ── Imports ───────────────────────────────
use broshot_core::settings::After;
use iro_ui::rune::{El, col, el, row};
use iro_ui::style::Look;
use iro_ui::{Checkbox, IconButton, Panel, SelectOption, icons, tooltip};

use crate::app::App;
use crate::parts::fields;
use crate::presets::{self, Goes};
use crate::theme::{color, hint, px, unhovered};
use crate::{format, motion};

// ── Constants ─────────────────────────────
/// What the list offers beside the places.
const ASK: &str = "ask";
const NEW: &str = "new";
const LIST: f32 = 240.0;

/// What can happen besides saving: its name, what it's good for, and where the settings keep it.
type Extra = (&'static str, &'static str, fn(&mut After) -> &mut bool);
const COPY: Extra = ("Add to clipboard", "To paste it somewhere", |after| &mut after.copy);
const COPY_TEXT: Extra = ("Add its text to clipboard", "Mirage reads it on this PC", |after| &mut after.copy_text);
const EDIT: Extra = ("Open in the editor", "To crop it, draw on it or blur something", |after| &mut after.edit);

// ── Private helpers ───────────────────────
fn choose(s: &mut App, picked: &str) {
    let after = &mut s.settings.capture.after;
    match picked {
        // It's for the next screenshot, and its dialog is open.
        NEW => {
            (after.save, after.choose) = (true, false);
            s.settings.preset = presets::add(s);
        }
        ASK => (after.save, after.choose) = (true, true),
        id => {
            (after.save, after.choose) = (true, false);
            s.settings.preset = id.parse().unwrap_or(s.settings.preset);
        }
    }
}

/// The list to pick where screenshots go while they're saved, with a pencil that changes the place that's picked.
fn save_to(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let places = &s.settings.presets;
    let place = |one: &broshot_core::settings::Preset| {
        SelectOption::new(one.id.to_string(), &one.name).icon(&icons::FOLDER).hint(one.format.name())
    };
    let mut options: Vec<SelectOption> = places.iter().map(place).collect();
    if places.len() > 1 {
        options.push(SelectOption::new(ASK, "Ask each time").icon(&icons::HELP));
    }
    options.push(SelectOption::new(NEW, "New…").icon(&icons::PLUS));
    let (now, picked) = match presets::goes(s) {
        Goes::To(id) => (id.to_string(), Some(id)),
        Goes::Asks | Goes::Nowhere => (ASK.into(), None),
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
        Goes::Asks | Goes::Nowhere => hint(look, "You pick a place after each screenshot."),
        Goes::To(_) => {
            let preset = s.settings.in_use();
            let line = hint(look, format!("{}, as {}", format::short(&preset.folder), preset.format.name()));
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

// ── Public API ────────────────────────────
pub fn card(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let space = |n: u8| px(look, &format!("--iro-space-{n}"));
    let on = s.settings.capture.after.save;
    let name = if on { "Save to" } else { "Save to a folder" };
    let save = Checkbox::new(on).key("save").label(name).on_toggle(presets::flip_saving).build(look);
    // As high without the list, or the page would jump.
    let goes = row().w_full().min_h(px(look, "--iro-control-md")).gap(space(4)).items_center();
    let goes = goes.child(tooltip(save, "Keeps every screenshot"));
    let goes = goes.children(on.then(|| {
        let line = row().flex_wrap().gaps(space(2), space(4)).items_center();
        let line = line.child(save_to(s, look, layer)).child(place(s, look));
        motion::swap(look, "saves", line.grow(1.0).flex_basis(0.0).min_w(0.0))
    }));
    let forced = copies_anyway(s);
    let ticks = [
        tick(s, look, COPY, forced, forced.then_some("Always on while nothing else is")),
        tick(s, look, COPY_TEXT, false, (!s.settings.mirage.on).then_some("Turn on reading in Settings first")),
        tick(s, look, EDIT, false, None),
    ];
    let ticks = row().w_full().flex_wrap().gaps(space(3), space(5)).items_center().children(ticks);
    let rule = el().w_full().h(1.0).fill(color(look, "--iro-line"));
    let inside = col().w_full().gap(space(4)).px(space(2)).py(space(2)).child(goes).child(rule).child(ticks);
    unhovered(Panel::new().build(look, |_| inside).w_full()).role("group").label("After each screenshot")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn a_tick_says_whether_screenshots_are_saved_and_a_list_where() {
        let mut s = fake::app();
        choose(&mut s, "2");
        assert_eq!((presets::goes(&s), s.settings.preset), (Goes::To(2), 2));
        choose(&mut s, ASK);
        assert_eq!(presets::goes(&s), Goes::Asks);
        // Back to a place, which is asked for no more.
        choose(&mut s, "2");
        assert_eq!(presets::goes(&s), Goes::To(2));
        let mut rt = fake::window(s);
        rt.click("save");
        assert_eq!(presets::goes(&rt.state), Goes::Nowhere);
        rt.frame(0.5);
        assert!(rt.presented("change-place").is_none(), "nothing to pick while nothing is saved");
        rt.click("save");
        assert_eq!(presets::goes(&rt.state), Goes::To(2), "as it was");
        let mut s = fake::app();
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
        presets::flip_saving(&mut s);
        assert!(!copies_anyway(&s), "its text is copied");
        s.settings.mirage.on = false;
        assert!(copies_anyway(&s));
    }
}
