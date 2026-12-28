//! Folders: picking one in Windows' picker, opening one, and the first-run screen, which asks where screenshots go. Nothing
//! is written before the user says so.

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};

use iro_ui::rune::{El, FileDialogOptions, Tx, col};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, EmptyState, Variant, icons};

use crate::app::App;
use crate::shell::{Notice, center};
use crate::theme::px;
use crate::{format, library};

// ── Constants ─────────────────────────────
/// The folder that's offered, in the user's Pictures.
const USUAL: &str = "Broshot";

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

/// Takes `folder` for the first preset, once it's there and can be written to.
fn set_up(s: &mut App, folder: PathBuf) {
    let own = folder.clone();
    let make = move |_| {
        std::fs::create_dir_all(&own).map_err(|error| format!("Can't make {}: {error}", format::path(&own)))?;
        tempfile_in(&own).map_err(|error| format!("Can't save in {}: {error}", format::path(&own)))
    };
    s.jobs.run("set up", make, move |s, made, _| match made {
        Ok(()) => ready(s, folder),
        Err(why) => s.presets.folder_error = Some(why),
    });
}

/// Writes a file and takes it away again, as only that says whether a folder can be written to.
fn tempfile_in(folder: &Path) -> std::io::Result<()> {
    let file = folder.join(format!(".broshot-{}", std::process::id()));
    std::fs::write(&file, b"")?;
    std::fs::remove_file(&file)
}

fn ready(s: &mut App, folder: PathBuf) {
    s.presets.folder_error = None;
    s.settings.presets[0].folder = folder;
    s.settings.library.ready = true;
    library::look(s);
}

// ── Public API ────────────────────────────
/// Asks for a folder in Windows' picker; `then` gets the one picked.
pub fn pick(tx: &mut Tx, title: &str, then: impl FnOnce(&mut App, PathBuf) + 'static) {
    let options = FileDialogOptions { title: title.into(), ..FileDialogOptions::default() };
    tx.open_folder(options, |s: &mut App, picked, tx| match picked {
        Ok(Some(path)) => then(s, path),
        Ok(None) => {}
        Err(why) => s.fail("Couldn't open the folder picker", why.to_string(), tx),
    });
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

/// The first-run screen.
pub fn first_run(s: &App, look: &Look) -> El {
    // A picture shows no folder of this PC.
    let usual = if s.jobs.window().is_some() { pictures() } else { Some("C:/Users/you/Pictures".into()) };
    let usual = usual.map(|pictures| pictures.join(USUAL));
    let shown = usual.as_ref().map(|folder| format::path(folder));
    let own = Button::new("Choose a folder").key("choose-folder");
    let own = own.on_press(|_: &mut App, tx: &mut Tx| pick(tx, "Choose a folder for screenshots", set_up));
    let head = EmptyState::new("Where should screenshots go?").icon(&icons::CAMERA);
    let head = if let Some(shown) = shown { head.text(shown) } else { head };
    let head = head.action(|c| match usual {
        Some(folder) => {
            let use_it = Button::new("Use this folder").key("use-folder").variant(Variant::Primary);
            let use_it = use_it.on_press(move |s: &mut App| set_up(s, folder.clone()));
            vec![use_it.build(c), own.build(c)]
        }
        None => vec![own.variant(Variant::Primary).build(c)],
    });
    let error = s.presets.folder_error.as_ref().map(|why| Notice::new(BannerTone::Danger, why.as_str()).build(look));
    center(look, col().max_w(560.0).gap(px(look, "--iro-space-4")).child(head.build(look)).children(error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn the_first_run_asks_and_then_shows_the_pages() {
        let mut s = fake::app();
        s.settings.library.ready = false;
        let mut rt = fake::window(s);
        assert!(rt.elements().iter().all(|e| e.role != "tab"), "no pages yet");
        rt.click_by_role("button", "Use this folder");
        rt.update(|s, _| ready(s, "C:/path/to/Screenshots".into()));
        rt.frame(0.5);
        assert!(rt.elements().iter().any(|e| e.role == "tab"));
        assert_eq!(rt.state.settings.picked().folder, PathBuf::from("C:/path/to/Screenshots"));
    }

    #[test]
    fn windows_knows_the_pictures_folder() {
        assert!(pictures().is_some_and(|folder| folder.is_absolute()));
    }
}
