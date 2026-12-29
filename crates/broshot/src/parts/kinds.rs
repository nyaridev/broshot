//! Kinds: how each way to take a screenshot is shown, the same everywhere: its icon, and what it does in the user's words.

use iro_ui::rune::El;
use iro_ui::{Drawing, Glyph, Within, icons};

use crate::capture::Kind;

/// A way's icon, in the color of the words it's in. Two of the four have no filled drawing, so all of them are lines.
pub fn glyph(within: &impl Within, kind: Kind, size: f32) -> El {
    let icon = match kind {
        Kind::Area => &icons::SCAN,
        Kind::Window => &icons::APP_WINDOW,
        Kind::Screen => &icons::MONITOR,
        Kind::Again => &icons::REPEAT,
    };
    Glyph::new(icon).size(size).variant(Drawing::Normal).build(within)
}

pub fn about(kind: Kind, all_screens: bool) -> &'static str {
    match kind {
        Kind::Area => "Drag over a part of the screen",
        Kind::Window => "Click the window you want",
        Kind::Screen if all_screens => "Everything on all screens",
        Kind::Screen => "Everything on this screen",
        Kind::Again => "The same spot once more",
    }
}
