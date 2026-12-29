//! Swatches: a row of colors to pick one from, for what's drawn on a screenshot or over one.

// ── Imports ───────────────────────────────
use iro_ui::rune::{Color, El, el, row};
use iro_ui::style::Look;
use iro_ui::{headless, tooltip};

use crate::app::App;
use crate::theme::{color, px};

// ── Constants ─────────────────────────────
/// They're on pictures, so they don't follow the theme.
pub const COLORS: [(&str, [u8; 4]); 6] = [
    ("Red", [229, 57, 53, 255]),
    ("Yellow", [255, 193, 7, 255]),
    ("Green", [46, 160, 67, 255]),
    ("Blue", [33, 118, 255, 255]),
    ("Black", [17, 17, 17, 255]),
    ("White", [255, 255, 255, 255]),
];

// ── Public API ────────────────────────────
/// `label` says what the color is for; `pick` hears which of `COLORS` was pressed.
pub fn swatches(look: &Look, label: &str, picked: Option<usize>, pick: fn(&mut App, usize)) -> El {
    let swatch = |at: usize| {
        let (name, [r, g, b, _]) = COLORS[at];
        let (size, picked) = (px(look, "--iro-space-5"), picked == Some(at));
        let ring = if picked { color(look, "--iro-fg") } else { Color::TRANSPARENT };
        let dot = el().size(size, size).radius(size / 2.0).fill(Color::srgb_u8(r, g, b));
        let dot = dot.border(1.0, color(look, "--iro-line-strong"));
        let ringed = el().padding(2.0).radius(size).border(2.0, ring).child(dot);
        let ringed = ringed.focus_ring(2.0, 2.0, color(look, "--iro-focus")).key(format!("color-{name}"));
        let press = headless::Button::new(ringed).label(if picked { format!("{name}, picked") } else { name.into() });
        tooltip(press.on_press(move |s: &mut App| pick(s, at)).build(), name)
    };
    let all = row().gap(px(look, "--iro-space-1")).items_center().role("group").label(label);
    all.children((0..COLORS.len()).map(swatch))
}
