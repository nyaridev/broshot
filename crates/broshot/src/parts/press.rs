//! Press: buttons in a shape of the app's own, which answer the pointer, a press and the keyboard as iro-ui's do.

// ── Imports ───────────────────────────────
use iro_ui::headless;
use iro_ui::rune::{El, Tx};
use iro_ui::style::Look;

use crate::app::App;
use crate::motion;
use crate::theme::{color, mixed};

/// How a button looks: its fill, the one under the pointer, both in CSS, and the token of its edge.
pub struct Face {
    pub radius: f32,
    pub fill: &'static str,
    pub over: &'static str,
    pub edge: Option<&'static str>,
}

/// `inside` as a button. `label` is what a screen reader says.
pub fn button(
    look: &Look,
    key: String,
    label: String,
    face: Face,
    inside: El,
    press: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let (fast, calm) = (motion::curve(look, "--iro-dur-fast"), motion::curve(look, "--iro-dur"));
    let shape = inside.radius(face.radius).fill(mixed(look, face.fill));
    let shape = shape.hover_fill(mixed(look, face.over)).hover_motion(fast, calm);
    let shape = match face.edge {
        Some(edge) => shape.border(1.0, color(look, edge)),
        None => shape,
    };
    let shape = shape.focus_ring(2.0, 2.0, color(look, "--iro-focus")).key(key);
    headless::Button::new(shape).label(label).on_press(press).build().press_scale(0.985)
}
