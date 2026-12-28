//! Library: the folders it shows besides the presets' own, and what's kept where.

// ── Imports ───────────────────────────────
use std::path::PathBuf;

use iro_ui::rune::{El, Tx, row};
use iro_ui::style::Look;
use iro_ui::{Button, IconButton, Size, icons};

use crate::app::App;
use crate::parts::rows::{self, setting};
use crate::theme::px;
use crate::{folders, format, library};

// ── Private helpers ───────────────────────
fn add(s: &mut App, folder: PathBuf) {
    if !s.settings.folders().iter().any(|shown| folder.starts_with(shown)) {
        s.settings.library.folders.push(folder);
        library::look(s);
    }
}

fn preset(look: &Look, first: bool, name: &str, folder: &std::path::Path) -> El {
    setting(first, &format::path(folder), |_| row()).description(format!("From the preset {name}")).build(look)
}

fn extra(look: &Look, at: usize, folder: &std::path::Path) -> El {
    let button = IconButton::new(&icons::CLOSE, format!("Stop showing {}", format::path(folder)));
    let button = button.key(format!("remove-folder-{at}")).on_press(move |s: &mut App| {
        let folders = &mut s.settings.library.folders;
        if at < folders.len() {
            folders.remove(at);
            library::look(s);
        }
    });
    setting(false, &format::path(folder), move |c| button.build(c))
        .description("Its files stay where they are.")
        .build(look)
}

// ── Public API ────────────────────────────
pub fn card(s: &App, look: &Look) -> El {
    let presets = s.settings.presets.iter().filter(|preset| !preset.folder.as_os_str().is_empty());
    let mut lines: Vec<El> =
        presets.enumerate().map(|(at, one)| preset(look, at == 0, &one.name, &one.folder)).collect();
    lines.extend(s.settings.library.folders.iter().enumerate().map(|(at, folder)| extra(look, at, folder)));
    let buttons = |c: &std::rc::Rc<iro_ui::Computed>| {
        let again = Button::new("Look again").key("look-again").size(Size::Sm).icon(&icons::REFRESH);
        let new = Button::new("Add a folder").key("add-folder").size(Size::Sm).icon(&icons::FOLDER_PLUS);
        let new = new.on_press(|_: &mut App, tx: &mut Tx| folders::pick(tx, "Choose a folder to show", add));
        let again = again.on_press(|s: &mut App| {
            library::look(s);
            library::changed(s);
        });
        row().gap(px(c, "--iro-space-2")).child(again.build(c)).child(new.build(c))
    };
    // Said here, as this is where someone looks who moves to another PC.
    let kept = "Screenshots are ordinary files. Tags you add or remove by hand are kept only by Broshot on this PC.";
    lines.push(setting(lines.is_empty(), "More folders", buttons).description(kept).wrap(true).build(look));
    rows::card(look, &icons::IMAGES, "Library", lines)
}
