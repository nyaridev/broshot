//! Capture: the hotkeys, how a screenshot is taken: the wait before it, the pointer, and which screens; and the lines
//! that help to select an area.

// ── Imports ───────────────────────────────
use broshot_core::settings::{LONGEST_DELAY, WIDEST_GUIDE};
use iro_ui::rune::{El, col};
use iro_ui::style::Look;

use crate::app::App;
use crate::parts::fields;
use crate::parts::rows::{card, setting, switch};
use crate::parts::swatches::{COLORS, swatches};
use crate::{hotkeys, motion};

// ── Private helpers ───────────────────────
/// What helps to select an area to the pixel.
fn selecting(s: &App, look: &Look) -> El {
    let now = s.settings.capture.guides;
    let lines = ("Helper lines", "They cross at the pointer, over the screen and in the zoomed preview.");
    let lines = switch(look, true, lines, now.on, |s| s.settings.capture.guides.on = !s.settings.capture.guides.on);
    let how = now.on.then(|| {
        let picked = COLORS.iter().position(|(_, color)| color[..3] == now.color);
        let color = setting(false, "Line color", |_| {
            swatches(look, "Line color", picked, |s, at| {
                let [r, g, b, _] = COLORS[at].1;
                s.settings.capture.guides.color = [r, g, b];
            })
        });
        let width = setting(false, "Line width", |c| {
            let field = fields::number(s, "guide-width", "Line width", now.width, [1, WIDEST_GUIDE], |s, width| {
                s.settings.capture.guides.width = width;
            });
            fields::with_unit(c, field.build(c), now.width, "px")
        });
        col().w_full().child(color.build(look)).child(width.build(look))
    });
    card(look, "Selecting an area", None, None, vec![lines, motion::fold(look, "guides", how)])
}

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
    let taking = card(look, "Taking a screenshot", None, None, vec![delay, pointer, all]);
    vec![hotkeys::card(s, look), taking, selecting(s, look)]
}
