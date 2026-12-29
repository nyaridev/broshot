//! Theme: iro-ui's clean look as the settings ask for it, and small helpers for the app's own parts. Those take their
//! sizes and colors from the look's tokens, never raw values.

// ── Imports ───────────────────────────────
use std::path::Path;
use std::rc::Rc;

use broshot_core::settings::Theme;
use broshot_core::text::Fonts;
use iro_ui::paint::{Looks, font, ink};
use iro_ui::rune::text::decode_woff2;
use iro_ui::rune::{Color, Cx, El, TextStyle, text};
use iro_ui::style::sheet::Sheet;
use iro_ui::style::{Env, Look};
use iro_ui::{Computed, Node, Settings, Style, Within};

use crate::sheet::SHEET;

// ── Constants ─────────────────────────────
/// What marks something on a screenshot: a selection, an object's box. It's seen on light pictures and on dark ones,
/// which the look's own accent, black or white, isn't.
pub const MARK: [u8; 3] = [33, 118, 255];

// ── Public API ────────────────────────────
/// `MARK` as a color.
pub fn mark() -> Color {
    let [r, g, b] = MARK;
    Color::srgb_u8(r, g, b)
}

/// A window's look, light or dark as Settings says, or as the system does.
pub fn look<S>(theme: Theme, cx: &mut Cx<S>) -> Rc<Look> {
    let look = with(Sheet::default(), theme, cx);
    cx.help_look(iro_ui::help_look(&*look));
    look
}

/// The look inside the dialog that changes a preset, and nowhere else: the same with `sheet::SHEET` over it.
pub fn preset_look<S>(theme: Theme, cx: &mut Cx<S>) -> Rc<Look> {
    with(SHEET, theme, cx)
}

fn with<S>(sheet: Sheet, theme: Theme, cx: &mut Cx<S>) -> Rc<Look> {
    let dark = match theme {
        Theme::System => cx.system_dark(),
        Theme::Light => false,
        Theme::Dark => true,
    };
    iro_ui::look(
        Style::Clean,
        &Settings {
            theme: Some(if dark { "dark" } else { "light" }.into()),
            sheet,
            env: Env { reduced_motion: cx.is_reduced_motion(), ..Env::default() },
            ..Settings::default()
        },
    )
}

/// A token's length in points: `px(c, "--iro-space-2")`.
pub fn px(within: &impl Within, token: &str) -> f32 {
    let length = within.computed().length(token, 0.0);
    // One that isn't there would leave the room it's for at nothing, without a word.
    debug_assert!(length.is_some(), "{token} isn't one of the look's sizes");
    length.unwrap_or(0.0)
}

/// A token's color.
pub fn color(within: &impl Within, token: &str) -> Color {
    ink(within.computed(), token)
}

/// `node` with these style values, `var()` allowed. The style engine reads single properties only, so the shorthands the
/// app uses are spelled out here.
pub fn styled(node: Node, style: &[(&'static str, &str)]) -> Node {
    style.iter().fold(node, |node, (prop, value)| {
        let single: &[&'static str] = match *prop {
            "padding-block" => &["padding-top", "padding-bottom"],
            "padding-inline" => &["padding-left", "padding-right"],
            "border-radius" => &[
                "border-top-left-radius",
                "border-top-right-radius",
                "border-bottom-right-radius",
                "border-bottom-left-radius",
            ],
            one => return node.style(one, *value),
        };
        single.iter().fold(node, |node, prop| node.style(prop, *value))
    })
}

/// The app's own part with these style values; `iro_ui::paint::decorate` paints it.
pub fn part(within: &impl Within, tag: &'static str, style: &[(&'static str, &str)]) -> Looks {
    Looks::of(within.computed(), styled(Node::new(&[tag]), style))
}

/// The font a part with these `font-*` values has.
pub fn face(within: &impl Within, style: &[(&'static str, &str)]) -> TextStyle {
    font(&part(within, "span", style).rest)
}

/// `surface` without iro-ui's color for when the pointer is over it, for one that looks the same then: Rune changes that
/// color at once with the theme, while everything around it fades.
pub fn unhovered(mut surface: El) -> El {
    surface.vis.cold_mut().hover_fill = None;
    surface
}

/// Text in a `--iro-text-*` size and a color token.
pub fn words(within: &impl Within, s: impl Into<String>, size: &str, tone: &str) -> El {
    debug_assert!(within.computed().length(size, 0.0).is_some(), "{size} isn't one of the look's sizes");
    let size = format!("var({size})");
    text(s.into()).font(face(within, &[("font-size", &size)])).color(color(within, tone))
}

/// The name of what a page or a card is about: a video, a site, an open file.
pub fn title(within: &impl Within, s: impl Into<String>) -> El {
    let font = face(within, &[("font-size", "var(--iro-text-base)"), ("font-weight", "600")]);
    text(s.into()).font(font).color(color(within, "--iro-fg"))
}

/// The name of a part of a page, the first thing read in it.
pub fn heading(within: &impl Within, s: impl Into<String>) -> El {
    let font = face(within, &[("font-size", "var(--iro-text-lg)"), ("font-weight", "600")]);
    text(s.into()).font(font).color(color(within, "--iro-fg")).role("heading")
}

/// Words that explain, under what they're about.
pub fn hint(within: &impl Within, s: impl Into<String>) -> El {
    words(within, s, "--iro-text-sm", "--iro-fg-2").wrap()
}

/// A color in CSS, mixed by the style engine, for a state that iro-ui draws the same way.
pub fn mixed(within: &impl Within, css: &str) -> Color {
    ink(&part(within, "div", &[("background-color", css)]).rest, "background-color")
}

/// A part whose words and icons have the color of the token `tone`.
pub fn toned(within: &impl Within, tone: &str) -> Rc<Computed> {
    part(within, "span", &[("color", &format!("var({tone})"))]).rest
}

/// A color as a picture has it: red, green, blue and how solid it is.
pub fn bytes(color: Color) -> [u8; 4] {
    let [r, g, b, _] = color.alpha(1.0).premul_srgb(1.0);
    [r, g, b, color.a].map(|share| (share.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The look's font for words drawn into a picture. Letters it doesn't have come from Windows' own.
pub fn fonts(weight: f32) -> Fonts {
    let own = iro_ui::fonts::FILES[..2].iter().filter_map(|file| decode_woff2(file).ok());
    let windows = std::env::var_os("SystemRoot").map(|root| Path::new(&root).join("Fonts/segoeui.ttf"));
    let spare = windows.and_then(|file| std::fs::read(file).ok());
    Fonts::new(own.chain(spare), weight)
}

/// Text as `c` has it: its font and its color.
pub fn plain(c: &Computed, s: impl Into<String>) -> El {
    text(s.into()).font(font(c)).color(ink(c, "color"))
}
