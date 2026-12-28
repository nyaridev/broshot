//! Config: where the app keeps its settings and finds its parts, whether this is an installed build, and which arguments
//! are its own.

// ── Imports ───────────────────────────────
use std::env;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::system::{pick, start};

// ── Constants ─────────────────────────────
/// The app's id, which also names its settings folder. A build for trying the installer takes another, to stay apart from
/// the user's own copy.
pub const ID: &str = match option_env!("BROSHOT_TEST_ID") {
    Some(id) => id,
    None => "com.nyaridev.broshot",
};
/// A build made for the installer (the `installed` feature). Any other never updates or touches what starts with Windows.
pub const INSTALLED: bool = cfg!(feature = "installed");
/// Keeps the settings in another folder, for tests: `--data-dir C:/path/to/folder`.
const DATA_DIR: &str = "--data-dir";
/// Takes this picture in place of the screen, and leaves the hotkeys alone, for tests: `--screen C:/path/to/picture.png`.
const SCREEN: &str = "--screen";
/// Fills an empty `--data-dir` with this many made-up screenshots first, in a debug build: `--sample 8`.
const SAMPLE: &str = "--sample";
/// Where screenshots go that can't be saved where they belong, in the app's own folder.
const SAFE: &str = "Rescued screenshots";
/// Where the engine and the model are beside the program.
const ENGINE: &str = "engine";

// ── Private helpers ───────────────────────
fn after(name: &str) -> Option<PathBuf> {
    env::args_os().skip_while(|arg| arg != name).nth(1).map(PathBuf::from)
}

// ── Public API ────────────────────────────
/// The folder with `settings.json`.
pub fn dir() -> PathBuf {
    // Without the variable there's nowhere of the user's own to save; the folder of this run at least works.
    let usual = || env::var_os("APPDATA").map_or_else(|| PathBuf::from(ID), |data| PathBuf::from(data).join(ID));
    after(DATA_DIR).unwrap_or_else(usual)
}

/// Where screenshots go that can't be saved where they belong, from the folder with the settings.
pub fn safe(dir: &Path) -> PathBuf {
    dir.join(SAFE)
}

/// The picture a test takes in place of the screen.
pub fn screen() -> Option<PathBuf> {
    after(SCREEN)
}

/// How many made-up screenshots a new `--data-dir` gets; never without one, so the user's own folder stays as it is.
#[cfg(debug_assertions)]
pub fn sample() -> Option<usize> {
    after(DATA_DIR)?;
    after(SAMPLE)?.to_str()?.parse().ok()
}

/// The Mirage helper and the folder with its engine and model.
pub fn mirage() -> (PathBuf, PathBuf) {
    let beside = env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)).unwrap_or_default();
    let (helper, own) = (beside.join("broshot-mirage.exe"), beside.join(ENGINE));
    // A development run has them where `scripts/get-engine.py` puts them.
    let engine =
        if INSTALLED || own.is_dir() { own } else { Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(ENGINE) };
    (helper, engine)
}

/// Names the one copy that may run at a time: one for each data folder, so a test runs beside the user's own.
pub fn instance() -> String {
    let Some(folder) = after(DATA_DIR) else { return ID.into() };
    let mut hash = DefaultHasher::new();
    folder.hash(&mut hash);
    format!("{ID}.t{:x}", hash.finish())
}

/// The arguments meant for Rune (`--scene`, `--snap`…): all but the app's own.
pub fn others() -> Vec<String> {
    let mut args = env::args().skip(1);
    let mut others = Vec::new();
    while let Some(arg) = args.next() {
        if [DATA_DIR, SCREEN, SAMPLE].contains(&arg.as_str()) {
            args.next();
        } else if arg != start::HIDDEN && !pick::is_pick(&arg) {
            others.push(arg);
        }
    }
    others
}
