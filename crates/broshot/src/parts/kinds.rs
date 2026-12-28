//! Kinds: the icon of each way to take a screenshot.

use iro_ui::icons;
use iro_ui::rune::Icon;

use crate::capture::Kind;

pub fn icon_of(kind: Kind) -> &'static Icon {
    match kind {
        Kind::Area => &icons::SCAN,
        Kind::Window => &icons::APP_WINDOW,
        Kind::Screen => &icons::MONITOR,
        Kind::Again => &icons::REPEAT,
    }
}
