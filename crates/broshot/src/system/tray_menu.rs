//! Tray menu: what a right click on the tray icon opens, in the app's own look. Its rows are always the same: Rune opens the
//! window as large as what it showed last, so a row more would be cut off.

// ── Imports ───────────────────────────────
use broshot_core::settings::Theme;
use iro_ui::icons;
use iro_ui::rune::{self, AppHandle, Cx, El, Key, KeyEvent, OverlayHandle, Tx};

use super::popup::{self, Row};
use crate::app::{self, App};
use crate::capture::Kind;
use crate::parts::kinds::icon_of;
use crate::system::pick::Pick;
use crate::theme;

// ── Constants ─────────────────────────────
/// The list's key, which takes the arrow keys while the menu is open.
const LIST: &str = "tray-menu";

/// The menu's states on made-up data: `cargo run -- --window tray-menu --scene dark --snap menu.png`.
#[cfg(debug_assertions)]
const SCENES: &[Scene] = &[("light", |m| m.theme = Theme::Light), ("dark", |m| m.theme = Theme::Dark)];
#[cfg(not(debug_assertions))]
const SCENES: &[Scene] = &[];

// ── Types ─────────────────────────────────
/// What the menu shows, as the app was when it opened.
#[derive(Default)]
pub struct TrayMenu {
    /// The app and the menu's own window; none on made-up data.
    live: Option<(AppHandle<App>, OverlayHandle<TrayMenu>)>,
    theme: Theme,
}

/// A named state of the menu, for a picture.
type Scene = (&'static str, fn(&mut TrayMenu));

// ── Private helpers ───────────────────────
/// The rows, and what each does; a line does nothing.
fn rows() -> [(Row, Option<Pick>); 11] {
    let act = |icon, name: &str, pick| (Row::Act(icon, name.into()), Some(pick));
    let take = |kind: Kind| act(icon_of(kind), kind.name(), Pick::Take(kind));
    let [area, window, screen, again] = Kind::ALL.map(take);
    [
        area,
        window,
        screen,
        again,
        (Row::Line, None),
        act(&icons::HOME, "Open Broshot", Pick::Open),
        act(&icons::IMAGES, "Library", Pick::Library),
        act(&icons::FOLDER_OPEN, "Open the folder", Pick::Folder),
        act(&icons::SETTINGS, "Settings", Pick::Settings),
        (Row::Line, None),
        act(&icons::POWER, "Quit Broshot", Pick::Quit),
    ]
}

fn hide(m: &TrayMenu) {
    if let Some((_, menu)) = &m.live {
        menu.hide();
    }
}

fn choose(m: &mut TrayMenu, index: usize) {
    let picked = rows().into_iter().nth(index).and_then(|(_, pick)| pick);
    let Some((pick, (window, menu))) = picked.zip(m.live.as_ref()) else { return };
    let window = window.clone();
    // A capture must not have the menu on it.
    menu.after_hidden(move |_, _| window.update(move |s, tx| app::do_pick(s, pick, tx)));
    menu.hide();
}

fn view(m: &TrayMenu, cx: &mut Cx<TrayMenu>) -> El {
    let look = theme::look(m.theme, cx);
    popup::menu(&look, LIST, "Broshot", rows().map(|(row, _)| row).into(), choose)
}

fn key(m: &mut TrayMenu, event: &KeyEvent, _: &mut Tx) -> bool {
    let close = event.key == Key::Escape;
    if close {
        hide(m);
    }
    close
}

/// A click anywhere else takes the focus, which closes it.
fn focused(m: &mut TrayMenu, front: bool, _: &mut Tx) {
    if !front {
        hide(m);
    }
}

// ── Public API ────────────────────────────
/// Makes the menu, hidden until `show`.
pub fn add(window: &mut rune::App<App>) -> OverlayHandle<TrayMenu> {
    let app = window.handle();
    // Ready from the start, so the first right click opens it at once.
    let spec = popup::window(LIST, (224.0, 346.0), view, true).on_key(key).on_focus(focused).scenes(SCENES);
    let menu = window.overlay(spec, TrayMenu::default());
    let own = menu.clone();
    menu.update(move |m, _| m.live = Some((app, own)));
    menu
}

/// Opens the menu at the pointer, with the app as it is now.
pub fn show(s: &App, menu: &OverlayHandle<TrayMenu>) {
    let theme = s.settings.look.theme;
    menu.update(move |m, tx| {
        m.theme = theme;
        // No row is picked yet: the list takes the keys, so ↓ goes to the first one.
        tx.focus(LIST, false);
    });
    menu.show();
    menu.request_keys();
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::{Env, Runtime};

    use super::*;

    #[test]
    fn every_row_can_be_picked() {
        let mut rt = Runtime::new(TrayMenu::default(), view, (300.0, 480.0), Env::new(false, 1.0));
        rt.frame(0.0);
        for row in rows() {
            if let (Row::Act(_, label), _) = row {
                rt.click_by_role("menuitem", &label);
            }
        }
    }
}
