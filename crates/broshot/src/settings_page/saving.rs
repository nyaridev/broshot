//! Saving: whether screenshots are saved, the screenshots folder, and the places to save: the presets.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, Tx, col, row};
use iro_ui::style::Look;
use iro_ui::{Badge, BadgeTone, Button, IconButton, ListItem, Size, icons};

use crate::app::App;
use crate::parts::rows::{card, switch, under};
use crate::presets::{self, Goes};
use crate::theme::{px, words};
use crate::{folders, format, motion};

// ── Private helpers ───────────────────────
fn folder(s: &App, look: &Look) -> El {
    let small = px(look, "--iro-space-2");
    let folder = s.settings.library.folder.clone();
    let path = words(look, format::path(&folder), "--iro-text-sm", "--iro-fg").wrap_anywhere().selectable(true);
    let open = Button::new("Open").key("open-folder").size(Size::Sm).icon(&icons::FOLDER_OPEN);
    let open = open.on_press(move |s: &mut App, tx: &mut Tx| folders::open(s, folder.clone(), tx)).build(look);
    let change = Button::new("Change").key("change-folder").size(Size::Sm).icon(&icons::FOLDER_EDIT);
    let change = change.on_press(|_: &mut App, tx: &mut Tx| folders::choose(tx)).build(look);
    let line = row().w_full().flex_wrap().gap(small).items_center();
    let line = line.child(col().grow(1.0).flex_basis(240.0).min_w(0.0).child(path)).child(open).child(change);
    let error = folders::error(s, look).map(|error| col().w_full().pt(small).child(error));
    let inside = col().w_full().child(line).child(motion::fold(look, "folder-error", error));
    let about = "Used by every place below without a folder of its own.";
    card(look, "Screenshots folder", Some(about), None, vec![under(look, inside)])
}

/// Whether screenshots are saved at all, as on the Capture page.
fn saves(s: &App, look: &Look) -> El {
    let words = ("Save screenshots", "When off, they're only added to the clipboard or opened in the editor.");
    let saves = switch(look, true, words, s.settings.capture.after.save, presets::flip_saving);
    card(look, "New screenshots", None, None, vec![saves])
}

fn places(s: &App, look: &Look) -> El {
    let line = |(at, preset): (usize, &broshot_core::settings::Preset)| {
        let id = preset.id;
        let usual = preset.folder.as_os_str().is_empty();
        let place = if usual { "The screenshots folder".into() } else { format::path(&preset.folder) };
        let used = (presets::goes(s) == Goes::To(id)).then(|| Badge::new("In use").tone(BadgeTone::Neutral));
        let edit = IconButton::new(&icons::PENCIL, format!("Change {}", preset.name)).key(format!("edit-preset-{id}"));
        let edit = edit.on_press(move |s: &mut App| s.presets.editing = Some(id));
        let item = ListItem::new(preset.name.as_str()).icon(&icons::FOLDER);
        let item = item.description(format!("{place}, as {}", preset.format.name())).actions(move |c| {
            let line = row().gap(px(c, "--iro-space-2")).items_center();
            line.children(used.map(|used| used.build(c))).child(edit.build(c))
        });
        let item = if at == 0 { item } else { item.follows(false) };
        motion::line(look, format!("preset-{id}"), item.build(look))
    };
    let lines = s.settings.presets.iter().enumerate().map(line).collect();
    let new = Button::new("New").key("new-preset").size(Size::Sm).icon(&icons::PLUS);
    let new = new.on_press(|s: &mut App| _ = presets::add(s)).build(look);
    let about = "Each has a folder, a file name and a file type. Pick one on the Capture page.";
    card(look, "Places to save", Some(about), Some(new), lines)
}

// ── Public API ────────────────────────────
pub fn cards(s: &App, look: &Look) -> Vec<El> {
    vec![saves(s, look), folder(s, look), places(s, look)]
}
