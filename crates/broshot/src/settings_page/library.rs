//! Library: the screenshots folder and changing it, and the other folders the library shows.

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};

use iro_ui::rune::{El, Tx, col, row};
use iro_ui::style::Look;
use iro_ui::{Button, IconButton, Property, PropertyList, Size, Variant, icons};

use crate::app::App;
use crate::parts::rows::{self, setting};
use crate::theme::{px, words};
use crate::{folders, format, library, motion};

// ── Constants ─────────────────────────────
/// Said here, as this is where someone looks who moves to another PC.
const KEPT: &str =
    "Screenshots are ordinary files. Tags you add or remove by hand are kept only by Broshot on this PC.";

// ── Private helpers ───────────────────────
fn add(s: &mut App, folder: PathBuf) {
    s.settings.keep_showing(folder);
    library::look(s);
}

fn extra(look: &Look, at: usize, folder: &Path) -> El {
    let button = IconButton::new(&icons::CLOSE, format!("Stop showing {}", format::path(folder)));
    let button = button.key(format!("remove-folder-{at}")).on_press(move |s: &mut App| {
        let folders = &mut s.settings.library.folders;
        if at < folders.len() {
            folders.remove(at);
            library::look(s);
        }
    });
    let line = setting(at == 0, &format::path(folder), move |c| button.build(c));
    let line = line.description("Shown in the library too.").build(look);
    motion::line(look, format!("folder-{}", folder.display()), line)
}

// ── Public API ────────────────────────────
pub fn card(s: &App, look: &Look) -> El {
    let [small, space] = ["--iro-space-2", "--iro-space-3"].map(|space| px(look, space));
    let path = format::path(&s.settings.library.folder);
    let folder = [Property::new("Folder", path.as_str()).mono().copy(path.as_str())];
    let folder = PropertyList::new("library", &folder).build(look);
    let other = Button::new("Use another folder").key("change-folder").size(Size::Sm).icon(&icons::FOLDER_OPEN);
    let other = other.on_press(|_: &mut App, tx: &mut Tx| folders::choose(tx));
    let more = Button::new("Show one more").key("add-folder").size(Size::Sm).icon(&icons::FOLDER_PLUS);
    let more = more.on_press(|_: &mut App, tx: &mut Tx| folders::pick(tx, "Choose a folder to show", add));
    let again = Button::new("Look again").key("look-again").size(Size::Sm).variant(Variant::Ghost);
    let again = again.icon(&icons::REFRESH).on_press(|s: &mut App| {
        library::look(s);
        library::changed(s);
    });
    let buttons = row().w_full().flex_wrap().gap(small);
    let buttons = buttons.child(other.build(look)).child(more.build(look)).child(again.build(look));
    let head = col().w_full().gap(small).px(space).pb(small).child(folder).children(folders::error(s, look));
    let mut lines = vec![head.child(buttons)];
    lines.extend(s.settings.library.folders.iter().enumerate().map(|(at, folder)| extra(look, at, folder)));
    let kept = words(look, KEPT, "--iro-text-xs", "--iro-fg-3").wrap();
    lines.push(row().w_full().px(space).pt(small).pb(space).child(kept).key("kept"));
    rows::card(look, &icons::FOLDER, "Library", lines)
}
