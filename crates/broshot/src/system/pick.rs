//! Pick: what a right click on Broshot's taskbar button offers: each way to take a screenshot, the library, Settings and
//! Quit. Windows draws that menu, and starts the app again with an argument for what's picked; that start hands it to the
//! running copy. The tray's menu picks the same things, and other programs can: `broshot --pick=area`.

// ── Imports ───────────────────────────────
use iro_ui::rune::{JumpItem, JumpList, set_jump_list};

use crate::capture::Kind;
use crate::config::INSTALLED;

// ── Constants ─────────────────────────────
/// What every argument here starts with, so nothing else takes it for its own.
const PICK: &str = "--pick=";
/// Each pick, its argument and its words.
const PICKS: [(Pick, &str, &str); 9] = [
    (Pick::Take(Kind::Area), "area", "Take an area"),
    (Pick::Take(Kind::Window), "window", "Take a window"),
    (Pick::Take(Kind::Screen), "screen", "Take the full screen"),
    (Pick::Take(Kind::Again), "again", "Take the last area again"),
    (Pick::Library, "library", "Library"),
    (Pick::Folder, "folder", "Open the folder"),
    (Pick::Settings, "settings", "Settings"),
    (Pick::Open, "open", "Open Broshot"),
    (Pick::Quit, "quit", "Quit Broshot"),
];
/// Not in the taskbar button's menu: a click on the button does it.
const LEFT_OUT: [Pick; 1] = [Pick::Open];

// ── Types ─────────────────────────────────
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Open,
    Take(Kind),
    Library,
    /// The folder screenshots are saved in.
    Folder,
    Settings,
    Quit,
}

// ── Public API ────────────────────────────
/// Whether an argument is one of the menu's.
pub fn is_pick(arg: &str) -> bool {
    arg.starts_with(PICK)
}

/// What a start with these arguments was for, when it came from the menu.
pub fn picked(args: impl IntoIterator<Item = String>) -> Option<Pick> {
    args.into_iter().find_map(|arg| {
        let asked = arg.strip_prefix(PICK)?;
        PICKS.iter().find(|(_, name, _)| *name == asked).map(|(pick, ..)| *pick)
    })
}

/// Fills the taskbar button's menu. A development run leaves it alone: its entries would start that build from the
/// installed app's button.
pub fn offer() {
    if !INSTALLED {
        return;
    }
    // Tasks, not a category of their own: Windows shows no categories while its "recently opened items" setting is off.
    let tasks = PICKS
        .iter()
        .filter(|(pick, ..)| !LEFT_OUT.contains(pick))
        .map(|(_, name, label)| JumpItem::new(*label, format!("{PICK}{name}")));
    set_jump_list(tasks.fold(JumpList::new(), JumpList::task));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_from_the_menu_says_what_was_picked() {
        let picked = |args: &[&str]| picked(args.iter().map(ToString::to_string));
        assert_eq!(picked(&["--hidden"]), None);
        assert_eq!(picked(&["--pick=area"]), Some(Pick::Take(Kind::Area)));
        assert_eq!(picked(&["--hidden", "--pick=quit"]), Some(Pick::Quit));
        assert_eq!(picked(&["--pick=nonsense"]), None);
    }
}
