//! Capture: the hotkeys, and how a screenshot is taken: the wait before it, the pointer, and which screens.

// ── Imports ───────────────────────────────
use broshot_core::settings::LONGEST_DELAY;
use iro_ui::rune::El;
use iro_ui::style::Look;

use crate::app::App;
use crate::hotkeys;
use crate::parts::fields;
use crate::parts::rows::{card, setting, switch};

// ── Public API ────────────────────────────
pub fn cards(s: &App, look: &Look) -> Vec<El> {
    let now = &s.settings.capture;
    let delay = setting(true, "Delay", |c| {
        let field = fields::number(s, "delay", "Seconds to wait", now.delay, [0, LONGEST_DELAY], |s, delay| {
            s.settings.capture.delay = delay;
        });
        fields::with_unit(c, field.build(c), now.delay, "s")
    });
    let delay = delay.description("Time to open a menu before the screenshot is taken.").build(look);
    let pointer = switch(look, false, ("Show the mouse pointer", "Draws it where it was."), now.pointer, |s| {
        s.settings.capture.pointer = !s.settings.capture.pointer;
    });
    let all = ("Full screen takes all screens", "Off, it takes only the one with the mouse on it.");
    let all = switch(look, false, all, now.all_screens, |s| {
        s.settings.capture.all_screens = !s.settings.capture.all_screens;
    });
    vec![hotkeys::card(s, look), card(look, "Taking a screenshot", None, None, vec![delay, pointer, all])]
}
