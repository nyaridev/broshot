//! Leaving: ending the app never loses a screenshot without a word. One on its way to the disk is waited for; for one that
//! couldn't be saved, and for marks in the editor, the app asks first.

// ── Imports ───────────────────────────────
use iro_ui::Variant;
use iro_ui::rune::{El, Tx};
use iro_ui::style::Look;

use super::confirm::Confirm;
use super::curtain;
use crate::app::{self, App};
use crate::{format, shots};

// ── State ─────────────────────────────────
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Staying,
    Asking,
    /// The app ends once the last screenshot is saved.
    Waiting,
}

// ── Private helpers ───────────────────────
/// What would be lost, in words.
fn stake(s: &App) -> Option<String> {
    let lost = s.shots.lost.len();
    if lost > 0 {
        return Some(format!("{} couldn't be saved and would be lost.", format::count(lost, "screenshot")));
    }
    let drawn = s.editor.as_ref().is_some_and(|editor| editor.unsaved());
    drawn.then(|| "What you drew in the editor would be lost.".into())
}

/// Something is on its way to the disk.
fn busy(s: &App) -> bool {
    s.shots.busy() || s.editor.as_ref().is_some_and(|editor| editor.saving)
}

// ── Public API ────────────────────────────
/// Whether ending the app now would lose something.
pub fn unsaved(s: &App) -> bool {
    busy(s) || stake(s).is_some()
}

/// Whether the end has to wait: for an answer, or for a screenshot on its way to the disk.
pub fn holds(s: &mut App) -> bool {
    shots::decide(s);
    if stake(s).is_some() {
        s.leaving = State::Asking;
    } else if busy(s) {
        s.leaving = State::Waiting;
    }
    s.leaving != State::Staying
}

/// Ends the app, after asking when something would be lost. The question needs the window, which may be in the tray.
pub fn quit(s: &mut App, tx: &mut Tx) {
    if !holds(s) {
        return curtain::go(s, tx);
    }
    if s.leaving == State::Asking {
        app::open(s);
    }
}

fn anyway(s: &mut App, tx: &mut Tx) {
    s.leaving = State::Staying;
    s.shots.lost.clear();
    s.editor = None;
    quit(s, tx);
}

/// Ends the app once the last screenshot is saved; drops the question when nothing would be lost any more.
pub fn poll(s: &mut App, tx: &mut Tx) -> bool {
    match s.leaving {
        State::Asking if stake(s).is_none() => s.leaving = State::Staying,
        State::Waiting if !busy(s) => {
            s.leaving = State::Staying;
            quit(s, tx);
        }
        _ => return false,
    }
    true
}

/// Draws the question while it's open.
pub fn dialog(s: &App, look: &Look, layer: &mut Vec<El>) {
    let (State::Asking, Some(stake)) = (s.leaving, stake(s)) else { return };
    let question = Confirm {
        key: "leaving",
        title: "Quit without saving?".into(),
        description: stake,
        confirm: "Quit",
        variant: Variant::Danger,
        busy: false,
    };
    question.build(look, layer, |s: &mut App| s.leaving = State::Staying, anyway);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn quitting_asks_while_a_screenshot_is_only_in_memory() {
        let mut rt = fake::window(fake::with_lost());
        rt.update(quit);
        rt.frame(0.1);
        rt.click_by_role("button", "Cancel");
        assert_eq!((rt.state.leaving, rt.state.shots.lost.len()), (State::Staying, 1));
        rt.frame(1.0);
        rt.update(quit);
        rt.frame(1.1);
        rt.click_by_role("button", "Quit");
        assert_eq!((rt.state.leaving, rt.state.shots.lost.len()), (State::Staying, 0));
    }

    #[test]
    fn quitting_waits_for_an_edited_picture_on_its_way_to_the_disk() {
        let mut s = fake::editing(crate::editor::Tool::Arrow, None);
        s.editor.as_mut().unwrap().saving = true;
        let mut rt = fake::window(s);
        rt.update(quit);
        assert_eq!(rt.state.leaving, State::Waiting, "it isn't asked about, as nothing is lost");
        assert!(unsaved(&rt.state), "an update waits too");
    }

    #[test]
    fn closing_to_the_tray_keeps_it_without_asking() {
        let mut rt = fake::window(fake::with_lost());
        rt.update(curtain::close);
        assert_eq!(rt.state.leaving, State::Staying);
        let mut s = fake::with_lost();
        s.settings.preferences.close_to_tray = false;
        let mut rt = fake::window(s);
        rt.update(curtain::close);
        assert_eq!(rt.state.leaving, State::Asking);
    }
}
