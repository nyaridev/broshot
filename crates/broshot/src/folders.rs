//! Folders: the screenshots folder, asked for at the first run and changed in Settings; picking any folder in Windows'
//! picker, and opening one. Nothing is written into a folder before the user says so, and none has to be chosen.

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};

use iro_ui::rune::{El, FileDialogOptions, Tx, col};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, EmptyState, Variant, icons};

use crate::app::App;
use crate::shell::{Confirm, Notice, center};
use crate::theme::px;
use crate::{format, library};

// ── Constants ─────────────────────────────
/// The folder that's offered, in the user's Pictures.
const USUAL: &str = "Broshot";

// ── State ─────────────────────────────────
#[derive(Default)]
pub struct State {
    /// The picked folder, waiting for a yes.
    asking: Option<Asked>,
    /// Why the last one can't be used.
    error: Option<String>,
}

struct Asked {
    folder: PathBuf,
    /// Something is in it already.
    filled: bool,
}

// ── Private helpers ───────────────────────
/// The user's Pictures folder, wherever Windows has it.
fn pictures() -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath};
    let mut found = std::ptr::null_mut();
    // SAFETY: on success `found` is a text that ends in a zero, which is this call's to free, as it is on failure.
    unsafe {
        let got = SHGetKnownFolderPath(&FOLDERID_Pictures, 0, std::ptr::null_mut(), &mut found);
        let path = (got == 0 && !found.is_null()).then(|| {
            let length = (0..).take_while(|at| *found.add(*at) != 0).count();
            PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(found, length)))
        });
        CoTaskMemFree(found.cast());
        path
    }
}

/// Writes a file and takes it away again, as only that says whether a folder can be written to.
fn try_in(folder: &Path) -> std::io::Result<()> {
    let file = folder.join(format!(".broshot-{}", std::process::id()));
    std::fs::write(&file, b"")?;
    std::fs::remove_file(&file)
}

/// The folder that's offered.
fn usual() -> Option<PathBuf> {
    pictures().map(|pictures| pictures.join(USUAL))
}

/// Goes on without a folder: screenshots are only added to the clipboard. The offered one is named for when that changes,
/// and made with the first screenshot that's saved.
fn save_none(s: &mut App) {
    let after = &mut s.settings.capture.after;
    (after.save, after.copy) = (false, true);
    ready(s, if s.jobs.window().is_some() { usual() } else { None }.unwrap_or_default());
}

/// Looks at a folder that was picked, then asks about it.
fn picked(s: &mut App, folder: PathBuf) {
    s.folders.error = None;
    if folder == s.settings.library.folder {
        return;
    }
    let own = folder.clone();
    let work = move |_| {
        try_in(&own).map_err(|error| format!("Can't save in {}: {error}", format::path(&own)))?;
        Ok(std::fs::read_dir(&own).is_ok_and(|mut inside| inside.next().is_some()))
    };
    s.jobs.run("look at the folder", work, move |s, looked, tx| {
        tx.animated();
        match looked {
            Ok(filled) => s.folders.asking = Some(Asked { folder, filled }),
            Err(why) => s.folders.error = Some(why),
        }
    });
}

/// Makes the folder that's offered and uses it: the button named it, so nothing is asked.
fn use_usual(s: &mut App, folder: PathBuf) {
    let own = folder.clone();
    let make = move |_| {
        let made = std::fs::create_dir_all(&own).and_then(|()| try_in(&own));
        made.map_err(|error| format!("Can't save in {}: {error}", format::path(&own)))
    };
    s.jobs.run("make the folder", make, move |s, made, tx| {
        tx.animated();
        match made {
            Ok(()) => ready(s, folder),
            Err(why) => s.folders.error = Some(why),
        }
    });
}

fn ready(s: &mut App, folder: PathBuf) {
    s.folders = State::default();
    s.settings.move_to(folder);
    s.settings.library.ready = true;
    library::look(s);
}

fn yes(s: &mut App) {
    if let Some(asked) = s.folders.asking.take() {
        ready(s, asked.folder);
    }
}

// ── Public API ────────────────────────────
/// Makes the folder that's offered, when that's where a screenshot goes: it was named, but may not be there yet. Any other
/// that's missing stays so (`save`).
pub fn make_usual(folder: &Path) {
    if usual().is_some_and(|usual| usual == folder) {
        // Without it the screenshot goes to the safe folder, and the card says why.
        let _ = std::fs::create_dir(folder);
    }
}

/// Asks for a folder in Windows' picker; `then` gets the one picked.
pub fn pick(tx: &mut Tx, title: &str, then: impl FnOnce(&mut App, PathBuf) + 'static) {
    let options = FileDialogOptions { title: title.into(), ..FileDialogOptions::default() };
    tx.open_folder(options, |s: &mut App, picked, tx| match picked {
        Ok(Some(path)) => then(s, path),
        Ok(None) => {}
        Err(why) => s.fail("Couldn't open the folder picker", why.to_string(), tx),
    });
}

/// Lets the user pick the screenshots folder.
pub fn choose(tx: &mut Tx) {
    pick(tx, "Choose a folder for screenshots", picked);
}

/// Opens a folder in Explorer.
pub fn open(s: &mut App, folder: PathBuf, tx: &mut Tx) {
    if folder.as_os_str().is_empty() {
        return crate::app::open(s);
    }
    if let Err(why) = tx.open_path(&folder) {
        s.fail("Couldn't open the folder", why.to_string(), tx);
    }
}

/// Shows a file in its folder.
pub fn reveal(s: &mut App, file: PathBuf, tx: &mut Tx) {
    if let Err(why) = tx.reveal_path(&file) {
        s.fail("Couldn't open the folder", why.to_string(), tx);
    }
}

/// Why the folder that was picked last can't be used.
pub fn error(s: &App, look: &Look) -> Option<El> {
    s.folders.error.as_ref().map(|why| Notice::new(BannerTone::Danger, why.as_str()).build(look))
}

/// Asks before the picked folder is used.
pub fn question(s: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(asked) = &s.folders.asking else { return };
    let mut about = Vec::new();
    if asked.filled {
        about.push("This folder isn't empty. Nothing in it is moved or deleted, and its pictures show in the library.");
    }
    about.push(if s.ready() {
        "The screenshots you have stay where they are, and stay in the library."
    } else {
        "You can change it later in Settings."
    });
    let question = Confirm {
        key: "folder",
        title: format!("Save screenshots in {}?", format::path(&asked.folder)),
        description: about.join(" "),
        confirm: "Use this folder",
        variant: Variant::Primary,
        busy: false,
    };
    question.build(look, layer, |s: &mut App| s.folders.asking = None, yes);
}

/// The first-run screen.
pub fn first_run(s: &App, look: &Look) -> El {
    // A picture shows no folder of this PC.
    let usual = if s.jobs.window().is_some() { usual() } else { Some("C:/Users/you/Pictures/Broshot".into()) };
    let own = Button::new("Choose a folder").key("choose-folder").variant(Variant::Primary);
    let own = own.on_press(|_: &mut App, tx: &mut Tx| choose(tx));
    let usual = usual.map(|folder| {
        let name = folder.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned();
        let button = Button::new(format!("Use {name}\\{USUAL}")).key("use-folder");
        button.on_press(move |s: &mut App| use_usual(s, folder.clone()))
    });
    let none = Button::new("Don't save them").key("save-none").variant(Variant::Ghost).on_press(save_none);
    let text = "Save your screenshots in a folder, or only add them to the clipboard. You can change it later.";
    let head = EmptyState::new("Broshot").icon(&icons::CAMERA).text(text);
    let buttons = [Some(own), usual, Some(none)].into_iter().flatten();
    let head = head.action(|c| buttons.map(|button| button.build(c)).collect());
    let column = col().max_w(560.0).gap(px(look, "--iro-space-4")).child(head.build(look));
    center(look, column.children(error(s, look)))
}

/// A folder was picked, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, folder: &str, filled: bool) {
    s.folders.asking = Some(Asked { folder: folder.into(), filled });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn the_first_run_asks_and_then_shows_the_pages() {
        let mut s = fake::app();
        s.settings.library = Default::default();
        let mut rt = fake::window(s);
        assert!(rt.elements().iter().all(|e| e.role != "tab"), "no pages yet");
        rt.click("choose-folder");
        rt.frame(0.1);
        rt.resolve_file_dialog(None).expect("the picker is open");
        rt.update(|s, _| pretend(s, "C:/path/to/Pictures", true));
        rt.frame(0.5);
        rt.click("folder-cancel");
        rt.frame(0.5);
        assert!(!rt.state.ready(), "nothing changes without a yes");
        rt.update(|s, _| pretend(s, "C:/path/to/Pictures", true));
        rt.frame(0.5);
        rt.click("folder-confirm");
        rt.frame(0.5);
        assert!(rt.elements().iter().any(|e| e.role == "tab"));
        assert_eq!(rt.state.settings.in_use().folder, PathBuf::from("C:/path/to/Pictures"));
    }

    #[test]
    fn no_folder_has_to_be_chosen() {
        let mut s = fake::app();
        s.settings.library = Default::default();
        s.settings.capture.after.copy = false;
        let mut rt = fake::window(s);
        rt.click("save-none");
        rt.frame(0.5);
        assert!(rt.state.ready() && rt.elements().iter().any(|e| e.role == "tab"));
        let after = rt.state.settings.capture.after;
        assert!(!after.save && after.copy, "it's on the clipboard instead");
    }

    #[test]
    fn windows_knows_the_pictures_folder() {
        assert!(pictures().is_some_and(|folder| folder.is_absolute()));
    }
}
