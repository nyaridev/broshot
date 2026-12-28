//! Capture: how a screenshot is taken: the wait before it, the pointer, and which screens.

// ── Imports ───────────────────────────────
use broshot_core::settings::LONGEST_DELAY;
use iro_ui::icons;
use iro_ui::rune::El;
use iro_ui::style::Look;

use crate::app::App;
use crate::parts::fields;
use crate::parts::rows::{card, setting, switch};

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look) -> El {
    let now = &s.settings.capture;
    let delay = setting(true, "Wait before the screenshot", |c| {
        let field = fields::number(s, "delay", "Seconds to wait", now.delay, [0, LONGEST_DELAY], |s, delay| {
            s.settings.capture.delay = delay;
        });
        field.unit("s").build(c).w(fields::NUMBER)
    });
    let delay = delay.description("Time to open a menu that closes when another key is pressed.").build(look);
    let pointer = switch(look, false, ("Include the mouse pointer", "It's drawn where it was."), now.pointer, |s| {
        s.settings.capture.pointer = !s.settings.capture.pointer;
    });
    let all = ("Full screen takes every screen", "Otherwise only the one with the pointer.");
    let all = switch(look, false, all, now.all_screens, |s| {
        s.settings.capture.all_screens = !s.settings.capture.all_screens;
    });
    card(look, &icons::CAMERA, "Taking a screenshot", vec![delay, pointer, all])
}
