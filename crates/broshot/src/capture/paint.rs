//! Paint: how the frozen screen looks while something is selected on it: all of it dimmed but the marked part, with its
//! size, a magnifier at the pointer and a line on what to do. It draws into plain pixels, so a test can look at it without
//! a window, and uses iro-ui's colors and font, so it belongs to the rest of the app.
//!
//! It draws again with every move of the mouse, on a picture as large as all screens: only the parts that changed, from
//! pieces that are drawn once. Pixels here are blue, green, red, as Windows draws them; `Picture` only holds them.

// ── Imports ───────────────────────────────
use broshot_core::layers::{self, Lens, Sprite};
use broshot_core::settings::Guides;
use broshot_core::text::{Fonts, blend};
use broshot_core::{Area, Picture};
use iro_ui::style::Look;
use iro_ui::{Settings, Style};

use super::select::{Point, Select};
use crate::theme;

// ── Constants ─────────────────────────────
/// How much of the light is left where nothing is marked, of 256.
const DIM: u16 = 128;
/// The magnifier shows this many pixels across, each this large, in points.
const SHOWN: i32 = 17;
const LARGE: f32 = 8.0;
/// Room between the pointer and the magnifier, between a mark and its label, and to a screen's edge, in points.
const AWAY: f32 = 20.0;
const GAP: f32 = 8.0;
const TEXT: f32 = 13.0;
const HINT_AREA: &str =
    "Drag to select an area   ·   Click to take a window   ·   Arrow keys move by a pixel   ·   Esc cancels";
const HINT_WINDOW: &str = "Click to take a window   ·   Esc cancels";

// ── Types ─────────────────────────────────
/// The colors, in the order the pixels have, and the font.
#[derive(Clone)]
pub struct Ink {
    surface: [u8; 4],
    line: [u8; 4],
    words: [u8; 4],
    accent: [u8; 4],
    fonts: Fonts,
    /// The lines in the magnifier.
    pub guides: Guides,
}

/// A box with words in it, drawn once for as long as they stay.
struct Label {
    words: String,
    scale: f32,
    sprite: Sprite,
}

/// The magnifier without the pixels it shows: how solid each place of its shape is, and the lines over them.
struct Glass {
    scale: f32,
    /// How large a pixel is in it, and how long its sides are.
    large: i32,
    side: i32,
    mask: Vec<u8>,
    lines: Sprite,
}

/// What's drawn over the dimmed picture, and where.
#[derive(Clone, Default, PartialEq)]
struct Drawn {
    /// The marked part, and how wide the line around it is.
    marked: Option<(Area, i32)>,
    /// The lines through the pointer, across its screen and down.
    guides: Option<[Area; 2]>,
    /// The magnifier and the pixel in its middle.
    glass: Option<(Area, Point)>,
    size: Option<Area>,
    hint: Option<Area>,
}

/// The frozen screen, ready to be drawn on.
pub struct Paint {
    bright: Picture,
    /// What the window shows.
    pub shown: Picture,
    ink: Ink,
    now: Drawn,
    glass: Option<Glass>,
    size: Option<Label>,
    hint: Option<Label>,
}

// ── Private helpers ───────────────────────
/// How far a pixel is from the edge of a box with round corners, minus being inside.
fn from_edge(area: Area, radius: f32, x: i32, y: i32) -> f32 {
    let half = (area.width as f32 / 2.0, area.height as f32 / 2.0);
    let dx = ((x - area.x) as f32 + 0.5 - half.0).abs() - half.0 + radius;
    let dy = ((y - area.y) as f32 + 0.5 - half.1).abs() - half.1 + radius;
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
}

/// A box with round corners and a line along its edge.
fn plate(to: &mut Picture, area: Area, radius: f32, fill: [u8; 4], line: [u8; 4], wide: f32) {
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let away = from_edge(area, radius, x, y);
            blend(to, x, y, fill, 0.5 - away);
            blend(to, x, y, line, (0.5 - away).min(away + wide + 0.5));
        }
    }
}

fn outline(to: &mut Picture, area: Area, color: [u8; 4], share: f32) {
    for x in area.x..area.right() {
        blend(to, x, area.y, color, share);
        blend(to, x, area.bottom() - 1, color, share);
    }
    for y in area.y + 1..area.bottom() - 1 {
        blend(to, area.x, y, color, share);
        blend(to, area.right() - 1, y, color, share);
    }
}

fn grown(area: Area, by: i32) -> Area {
    Area {
        x: area.x - by,
        y: area.y - by,
        width: area.width + 2 * by.unsigned_abs(),
        height: area.height + 2 * by.unsigned_abs(),
    }
}

/// The parts of `area` that aren't in `other`, four at most.
fn without(area: Area, other: Area) -> impl Iterator<Item = Area> {
    let part = |x: i32, y: i32, right: i32, bottom: i32| {
        (right > x && bottom > y).then(|| Area { x, y, width: right.abs_diff(x), height: bottom.abs_diff(y) })
    };
    let (x, y, right, bottom) = (area.x, area.y, area.right(), area.bottom());
    let parts = match area.within(other) {
        None => [Some(area), None, None, None],
        Some(both) => [
            part(x, y, right, both.y),
            part(x, both.bottom(), right, bottom),
            part(x, both.y, both.x, both.bottom()),
            part(both.right(), both.y, right, both.bottom()),
        ],
    };
    parts.into_iter().flatten()
}

/// The line around a marked part, `wide` pixels outside it, so not a pixel of it is hidden.
fn ring((marked, wide): (Area, i32)) -> impl Iterator<Item = Area> {
    without(grown(marked, wide), marked)
}

/// Two lines that cross at the pointer, from edge to edge of its screen. A wide one has the pointer's pixel in its middle.
fn guides((x, y): Point, screen: Area, wide: i32) -> [Area; 2] {
    let (before, wide) = ((wide - 1) / 2, wide.unsigned_abs());
    [Area { y: y - before, height: wide, ..screen }, Area { x: x - before, width: wide, ..screen }]
}

/// Where something was and where it is now: one part when they touch, as most moves are short.
fn moved(before: Option<Area>, now: Option<Area>, parts: &mut Vec<Area>) {
    match (before, now) {
        (Some(a), Some(b)) if a.within(b).is_some() => {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            let (right, bottom) = (a.right().max(b.right()), a.bottom().max(b.bottom()));
            parts.push(Area { x, y, width: right.abs_diff(x), height: bottom.abs_diff(y) });
        }
        _ => parts.extend(before.into_iter().chain(now)),
    }
}

/// `area` moved so all of it is on `screen`, where it fits.
fn kept_on(area: Area, screen: Area, gap: i32) -> Area {
    let x = area.x.min(screen.right() - gap - area.width as i32).max(screen.x + gap);
    let y = area.y.min(screen.bottom() - gap - area.height as i32).max(screen.y + gap);
    Area { x, y, ..area }
}

// ── Public API ────────────────────────────
impl Ink {
    pub fn new(dark: bool) -> Ink {
        let theme = Some(if dark { "dark" } else { "light" }.into());
        let look = iro_ui::look(Style::Clean, &Settings { theme, ..Settings::default() });
        let look: &Look = &look;
        let color = |token: &str| {
            let [r, g, b, _] = theme::bytes(theme::color(look, token));
            [b, g, r, 255]
        };
        Ink {
            surface: color("--iro-surface"),
            line: color("--iro-line-strong"),
            words: color("--iro-fg"),
            accent: [theme::MARK[2], theme::MARK[1], theme::MARK[0], 255],
            fonts: theme::fonts(500.0),
            guides: Guides::default(),
        }
    }
}

impl Label {
    fn new(ink: &Ink, words: &str, scale: f32) -> Label {
        let size = TEXT * scale;
        let (wide, high) = ink.fonts.measure(words, size);
        let (pad, over) = ((10.0 * scale).round(), (5.0 * scale).round());
        let (width, height) = ((wide + pad * 2.0).round() as u32, (high + over * 2.0).round() as u32);
        let sprite = Sprite::new(width, height, |to| {
            plate(to, to.area(), 8.0 * scale, ink.surface, ink.line, scale.round());
            ink.fonts.draw(to, words, (pad, over), size, ink.words);
        });
        Label { words: words.into(), scale, sprite }
    }

    /// The label in `slot` with these words, drawn again when it had others. Says whether it did.
    fn of<'a>(slot: &'a mut Option<Label>, ink: &Ink, words: &str, scale: f32) -> (&'a Label, bool) {
        let other = slot.as_ref().is_none_or(|label| label.words != words || label.scale != scale);
        if other {
            *slot = None;
        }
        (slot.get_or_insert_with(|| Label::new(ink, words, scale)), other)
    }

    /// Where it is from `x` and `y` on, kept on `screen`.
    fn place(&self, x: f32, y: f32, screen: Area) -> Area {
        let (width, height) = (self.sprite.width, self.sprite.height);
        let area = Area { x: x.round() as i32, y: y.round() as i32, width, height };
        kept_on(area, screen, (GAP * self.scale) as i32)
    }
}

impl Glass {
    fn new(ink: &Ink, scale: f32) -> Glass {
        let large = (LARGE * scale).round() as i32;
        let side = SHOWN * large;
        let (radius, whole) = (12.0 * scale, Area { x: 0, y: 0, width: side as u32, height: side as u32 });
        let places = (0..side).flat_map(|y| (0..side).map(move |x| (x, y)));
        let solid = |(x, y)| ((0.5 - from_edge(whole, radius, x, y)).clamp(0.0, 1.0) * 255.0).round() as u8;
        let middle = SHOWN / 2 * large;
        // A line across and one down through the pixel under the pointer, up to the frame on both sides.
        let Guides { on, color: [r, g, b], width } = ink.guides;
        let (wide, frame) = ((scale * width as f32).round().max(1.0) as i32, scale.round() as i32);
        let start = middle + (large - wide) / 2;
        let near = middle - large / 2..middle + large + large / 2;
        let lines = Sprite::new(side as u32, side as u32, |to| {
            plate(to, whole, radius, [0; 4], ink.line, scale.round());
            for along in (frame..side - frame).filter(|along| on && !near.contains(along)) {
                for across in start..start + wide {
                    blend(to, along, across, [b, g, r, 255], 0.8);
                    blend(to, across, along, [b, g, r, 255], 0.8);
                }
            }
            // The pixel under the pointer: a light line in a dark one, which shows on any color.
            let one = Area { x: middle, y: middle, width: large as u32, height: large as u32 };
            outline(to, grown(one, 2), [0, 0, 0, 255], 0.7);
            outline(to, grown(one, 1), [255; 4], 1.0);
        });
        Glass { scale, large, side, mask: places.map(solid).collect(), lines }
    }

    /// Where it is for a pointer at `x` and `y`: beside it, and on its other side where there's no room.
    fn place(&self, (x, y): Point, screen: Area) -> Area {
        let (away, side) = ((AWAY * self.scale) as i32, self.side);
        let beside = |at: i32, end: i32| if at + away + side + away / 2 <= end { at + away } else { at - away - side };
        let area = Area {
            x: beside(x, screen.right()),
            y: beside(y, screen.bottom()),
            width: side as u32,
            height: side as u32,
        };
        kept_on(area, screen, 0)
    }
}

impl Paint {
    /// `bright` is the frozen picture.
    pub fn new(bright: Picture, ink: Ink) -> Paint {
        let shown = layers::dimmed(&bright, DIM);
        Paint { shown, bright, ink, now: Drawn::default(), glass: None, size: None, hint: None }
    }

    /// The frozen picture, on which nothing is ever drawn.
    pub fn picture(&self) -> &Picture {
        &self.bright
    }

    /// Draws `part` anew: the frozen picture, and over it all there is now.
    fn compose(&mut self, part: Area) {
        layers::dim(&self.bright, &mut self.shown, part, DIM);
        for line in self.now.guides.into_iter().flatten().filter_map(|line| line.within(part)) {
            let [r, g, b] = self.ink.guides.color;
            layers::fill(&mut self.shown, line, [b, g, r, 255]);
        }
        // Over the lines: what's marked shows as it will be taken.
        if let Some(marked) = self.now.marked {
            if let Some(inside) = marked.0.within(part) {
                layers::copy(&self.bright, &mut self.shown, inside);
            }
            for line in ring(marked).filter_map(|line| line.within(part)) {
                layers::fill(&mut self.shown, line, self.ink.accent);
            }
        }
        if let (Some((area, (x, y))), Some(glass)) = (self.now.glass, &self.glass) {
            let (at, large, side) = ((x - SHOWN / 2, y - SHOWN / 2), glass.large as u32, glass.side as u32);
            let lens = Lens { from: &self.bright, at, large, mask: &glass.mask, side };
            lens.lay(&mut self.shown, (area.x, area.y), part);
            glass.lines.lay(&mut self.shown, (area.x, area.y), part);
        }
        for (area, label) in [(self.now.size, &self.size), (self.now.hint, &self.hint)] {
            if let (Some(area), Some(label)) = (area, label) {
                label.sprite.lay(&mut self.shown, (area.x, area.y), part);
            }
        }
    }

    /// Draws `select` as it is now; gives the parts of the picture that changed. `scale` is that of the pointer's
    /// screen, 1 at 100%.
    pub fn draw(&mut self, select: &Select, scale: f32) -> Vec<Area> {
        let screen = select.screen();
        let thin = scale.round().max(1.0) as i32;
        let marked = select.marked().and_then(|marked| marked.within(self.bright.area())).map(|area| (area, 2 * thin));
        let mut now = Drawn { marked, ..Drawn::default() };
        if !select.windows_only {
            let glass = self.glass.take().filter(|glass| glass.scale == scale);
            let glass = self.glass.insert(glass.unwrap_or_else(|| Glass::new(&self.ink, scale)));
            now.glass = Some((glass.place(select.pointer, screen), select.pointer));
            let wide = (scale * self.ink.guides.width as f32).round().max(1.0) as i32;
            now.guides = self.ink.guides.on.then(|| guides(select.pointer, screen, wide));
        }
        let (mut other_size, mut other_hint) = (false, false);
        if let Some((marked, _)) = marked {
            let words = format!("{} × {}", marked.width, marked.height);
            let (label, other) = Label::of(&mut self.size, &self.ink, &words, scale);
            let over = marked.y as f32 - label.sprite.height as f32 - GAP * scale;
            // Over the mark, or inside it when it reaches the screen's top.
            let y = if over > screen.y as f32 { over } else { marked.y as f32 + GAP * scale };
            (now.size, other_size) = (Some(label.place(marked.x as f32, y, screen)), other);
        }
        if select.from.is_none() {
            let words = if select.windows_only { HINT_WINDOW } else { HINT_AREA };
            let (label, other) = Label::of(&mut self.hint, &self.ink, words, scale);
            let x = screen.x as f32 + (screen.width as f32 - label.sprite.width as f32) / 2.0;
            let area = label.place(x, screen.bottom() as f32 - 72.0 * scale, screen);
            (now.hint, other_hint) = (Some(area), other);
        }

        let before = std::mem::replace(&mut self.now, now.clone());
        let mut parts = Vec::new();
        if before.marked != now.marked {
            parts.extend([before.marked, now.marked].into_iter().flatten().flat_map(ring));
            match (before.marked, now.marked) {
                (Some((a, _)), Some((b, _))) => parts.extend(without(a, b).chain(without(b, a))),
                (a, b) => parts.extend(a.into_iter().chain(b).map(|(area, _)| area)),
            }
        }
        for at in 0..2 {
            let [before, now] = [before.guides, now.guides].map(|lines| lines.map(|lines| lines[at]));
            if before != now {
                moved(before, now, &mut parts);
            }
        }
        if before.glass != now.glass {
            moved(before.glass.map(|(area, _)| area), now.glass.map(|(area, _)| area), &mut parts);
        }
        if before.size != now.size || other_size {
            moved(before.size, now.size, &mut parts);
        }
        if before.hint != now.hint || other_hint {
            moved(before.hint, now.hint, &mut parts);
        }
        let parts: Vec<Area> = parts.into_iter().filter_map(|part| part.within(self.shown.area())).collect();
        parts.iter().for_each(|part| self.compose(*part));
        parts
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::capture::select::Input;

    /// A made-up desktop with two windows, in the order Windows draws pixels.
    pub fn desktop(width: u32, height: u32) -> Picture {
        let mut picture = Picture::filled(width, height, [120, 92, 70, 255]);
        let fonts = theme::fonts(400.0);
        let (w, h) = (width as i32, height as i32);
        for (area, title) in [
            (Area { x: w / 3, y: h / 6, width: width / 2, height: height / 2 }, "Notes"),
            (Area { x: w / 12, y: h / 4, width: width / 2, height: height / 2 }, "Browser"),
        ] {
            plate(&mut picture, area, 8.0, [252, 250, 250, 255], [200, 200, 200, 255], 1.0);
            fonts.draw(&mut picture, title, (area.x as f32 + 20.0, area.y as f32 + 12.0), 16.0, [40, 40, 40, 255]);
            for line in 0..6 {
                let at = (area.x as f32 + 20.0, area.y as f32 + 56.0 + line as f32 * 26.0);
                fonts.draw(&mut picture, "A line of text that somebody wrote here", at, 15.0, [90, 80, 70, 255]);
            }
        }
        picture
    }

    pub fn select(picture: &Picture, windows_only: bool) -> Select {
        let (w, h) = (picture.width, picture.height);
        let window = Area { x: w as i32 / 12, y: h as i32 / 4, width: w / 2, height: h / 2 };
        let pointer = (w as i32 / 2, h as i32 / 2);
        Select { windows_only, screens: vec![picture.area()], windows: vec![window], pointer, from: None }
    }

    #[test]
    fn the_marked_part_is_shown_as_it_was() {
        let desktop = desktop(1200, 800);
        let mut paint = Paint::new(desktop.clone(), Ink::new(false));
        let mut select = select(&desktop, false);
        paint.draw(&select, 1.0);
        select.pointer = (300, 300);
        select.hear(Input::Press);
        select.hear(Input::Move((700, 500)));
        paint.draw(&select, 1.0);
        for (x, y) in [(300, 300), (699, 499), (500, 400), (300, 500)] {
            assert_eq!(paint.shown.pixel(x, y), desktop.pixel(x, y), "{x}, {y}");
        }
        let outside = paint.shown.pixel(50, 50);
        assert_eq!(outside[0], desktop.pixel(50, 50)[0] / 2, "the rest is dimmed");
        assert_eq!(*paint.picture(), desktop, "the picture itself never changes");
    }

    #[test]
    fn the_lines_in_the_magnifier_are_as_the_settings_say() {
        let desktop = Picture::filled(1200, 800, [100, 100, 100, 255]);
        let select = select(&desktop, false);
        // How many of the pixels down the magnifier's left part have the lines' red.
        let red = |guides: Guides, scale: f32| {
            let mut ink = Ink::new(false);
            ink.guides = guides;
            let mut paint = Paint::new(desktop.clone(), ink);
            paint.draw(&select, scale);
            let (glass, _) = paint.now.glass.unwrap();
            let down = (glass.y..glass.bottom()).map(|y| paint.shown.pixel(glass.x as u32 + 20, y as u32));
            down.filter(|[b, g, r, _]| *r > 200 && *g < 60 && *b < 60).count()
        };
        let guides = Guides { on: true, color: [255, 0, 0], width: 3 };
        assert_eq!((red(guides, 1.0), red(guides, 2.0)), (3, 6));
        assert_eq!(red(Guides { width: 1, ..guides }, 1.0), 1);
        assert_eq!(red(Guides { on: false, ..guides }, 1.0), 0);
        // On the whole screen too, but not over what's marked.
        let mut ink = Ink::new(false);
        ink.guides = Guides { width: 1, ..guides };
        let mut paint = Paint::new(desktop.clone(), ink);
        let mut select = select.clone();
        paint.draw(&select, 1.0);
        let red = [0, 0, 255, 255];
        for (x, y) in [(0, 400), (1199, 400), (600, 0), (600, 799)] {
            assert_eq!(paint.shown.pixel(x, y), red, "{x}, {y}");
        }
        assert_ne!(paint.shown.pixel(0, 401), red);
        select.hear(Input::Press);
        select.hear(Input::Move((300, 200)));
        paint.draw(&select, 1.0);
        assert_eq!((paint.shown.pixel(0, 200), paint.shown.pixel(300, 799)), (red, red));
        assert_eq!(paint.shown.pixel(450, 200), desktop.pixel(450, 200), "the marked part's edge");
        assert_ne!(paint.shown.pixel(600, 0), red, "gone from where it was");
        assert_eq!(Guides::default().color, theme::MARK, "as everything else that's marked, until it's changed");
    }

    #[test]
    fn what_was_drawn_before_is_gone_after_the_next_draw() {
        let desktop = desktop(1200, 800);
        let mut select = select(&desktop, false);
        let mut paint = Paint::new(desktop.clone(), Ink::new(true));
        paint.draw(&select, 1.5);
        let (press, moves) =
            (Input::Press, [(700, 700), (20, 30), (640, 420), (641, 421), (1199, 799)].map(Input::Move));
        for input in [Input::Move((610, 730)), Input::Move((300, 200)), press].into_iter().chain(moves) {
            select.hear(input);
            let before = paint.shown.clone();
            let changed = paint.draw(&select, 1.5);
            let mut fresh = Paint::new(desktop.clone(), Ink::new(true));
            fresh.draw(&select, 1.5);
            assert_eq!(paint.shown, fresh.shown, "{input:?}");
            let differs = |x, y| before.pixel(x, y) != paint.shown.pixel(x, y);
            let told = |x: u32, y: u32| changed.iter().any(|part| part.contains((x as i32, y as i32)));
            let missed = (0..800).any(|y| (0..1200).any(|x| differs(x, y) && !told(x, y)));
            assert!(!missed, "all that changed is told");
        }
    }

    #[test]
    fn a_short_move_changes_little_on_a_large_screen() {
        let desktop = desktop(3840, 2160);
        let mut select = select(&desktop, false);
        let mut paint = Paint::new(desktop, Ink::new(true));
        paint.draw(&select, 1.5);
        let glass = 204 * 204;
        let mut pixels =
            |select: &Select| paint.draw(select, 1.5).iter().map(|part| part.width * part.height).sum::<u32>();
        select.hear(Input::Move((1925, 1084)));
        let moved = pixels(&select);
        // Each line is three pixels wide, and is drawn where it was and where it is.
        let lines = 2 * 3 * (3840 + 2160);
        assert!(
            moved < glass * 11 / 10 + lines,
            "{moved}: only the magnifier and the lines, not the words at the bottom"
        );
        assert_eq!(pixels(&select), 0, "nothing moved");
        select.hear(Input::Press);
        select.hear(Input::Move((3400, 1900)));
        pixels(&select);
        select.hear(Input::Move((3406, 1905)));
        let drawn = pixels(&select);
        assert!(drawn < 1475 * 816 / 10 + lines, "{drawn}: only the edges of the marked part, not all of it");
    }

    /// `BROSHOT_PICTURES=<folder> cargo test -p broshot pictures_of_the_selection -- --ignored`
    #[test]
    #[ignore = "makes pictures to look at"]
    fn pictures_of_the_selection() {
        let folder = std::path::PathBuf::from(std::env::var_os("BROSHOT_PICTURES").expect("a folder"));
        for (name, dark, scale, side) in [
            ("light-100", false, 1.0, (1280, 800)),
            ("dark-100", true, 1.0, (1280, 800)),
            ("dark-200", true, 2.0, (2560, 1600)),
        ] {
            let desktop = desktop(side.0, side.1);
            for step in ["open", "drag", "window"] {
                let mut select = select(&desktop, step == "window");
                if step == "drag" {
                    select.pointer = (side.0 as i32 / 5, side.1 as i32 / 3);
                    select.hear(Input::Press);
                    select.hear(Input::Move((side.0 as i32 * 3 / 5, side.1 as i32 * 2 / 3)));
                }
                let mut paint = Paint::new(desktop.clone(), Ink::new(dark));
                paint.draw(&select, scale);
                let save = |mut shown: Picture, after: &str| {
                    shown.rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
                    let png = shown.encode(broshot_core::picture::Format::Png, 90).unwrap();
                    std::fs::write(folder.join(format!("select-{name}-{step}{after}.png")), png).unwrap();
                };
                // As Windows shows the window over the frozen screen while it comes, a picture for each 25 ms.
                for ms in (0..=150).step_by(25).filter(|_| step == "open" && scale == 1.0) {
                    let solid = crate::capture::overlay::risen(std::time::Duration::from_millis(ms));
                    let mut mixed = layers::dimmed(&desktop, 256 - u16::from(solid));
                    let over = layers::dimmed(&paint.shown, u16::from(solid) + 1);
                    let both = mixed.rgba.iter_mut().zip(&over.rgba);
                    both.for_each(|(under, over)| *under = under.saturating_add(*over));
                    save(mixed, &format!("-{ms:03}"));
                }
                save(paint.shown, "");
            }
        }
    }
}
