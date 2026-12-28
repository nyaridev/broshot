//! Paint: how the frozen screen looks while something is selected on it: all of it dimmed but the marked part, with its
//! size, a magnifier at the pointer and a line on what to do. It draws into plain pixels, so a test can look at it without
//! a window, and uses iro-ui's colors and font, so it belongs to the rest of the app.
//!
//! Pixels here are blue, green, red, as Windows draws them; `Picture` only holds them.

// ── Imports ───────────────────────────────
use broshot_core::text::{Fonts, blend};
use broshot_core::{Area, Picture};
use iro_ui::style::Look;
use iro_ui::{Settings, Style};

use super::select::Select;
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
}

/// The frozen screen, ready to be drawn on.
pub struct Paint {
    bright: Picture,
    dim: Picture,
    /// What the window shows.
    pub shown: Picture,
    ink: Ink,
    /// Where something is drawn over the dimmed picture.
    drawn: Vec<Area>,
}

// ── Private helpers ───────────────────────
fn dimmed(bright: &Picture) -> Picture {
    let mut dim = bright.clone();
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(8);
    let part = (dim.rgba.len() / threads).next_multiple_of(4).max(4);
    std::thread::scope(|scope| {
        for part in dim.rgba.chunks_mut(part) {
            scope.spawn(|| part.iter_mut().for_each(|light| *light = ((u16::from(*light) * DIM) >> 8) as u8));
        }
    });
    dim
}

fn copy(from: &Picture, to: &mut Picture, area: Area) {
    let Some(area) = area.within(to.area()) else { return };
    let (stride, left, long) = (to.width as usize * 4, area.x as usize * 4, area.width as usize * 4);
    for y in area.y as usize..area.bottom() as usize {
        let at = y * stride + left;
        to.rgba[at..at + long].copy_from_slice(&from.rgba[at..at + long]);
    }
}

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
        }
    }
}

impl Paint {
    /// `bright` is the frozen picture.
    pub fn new(bright: Picture, ink: Ink) -> Paint {
        let dim = dimmed(&bright);
        Paint { shown: dim.clone(), dim, bright, ink, drawn: Vec::new() }
    }

    /// The frozen picture, once nothing is drawn any more.
    pub fn into_picture(self) -> Picture {
        self.bright
    }

    /// A box with words in it, `middle` across, at `x` and `y` and kept on `screen`; gives where it is.
    fn label(&mut self, words: &str, at: (f32, f32), middle: bool, screen: Area, scale: f32) -> Area {
        let size = TEXT * scale;
        let (wide, high) = self.ink.fonts.measure(words, size);
        let (pad, over) = ((10.0 * scale).round(), (5.0 * scale).round());
        let (width, height) = ((wide + pad * 2.0).round() as u32, (high + over * 2.0).round() as u32);
        let x = if middle { at.0 - width as f32 / 2.0 } else { at.0 };
        let area = Area { x: x.round() as i32, y: at.1.round() as i32, width, height };
        let area = kept_on(area, screen, (GAP * scale) as i32);
        let ink = self.ink.clone();
        plate(&mut self.shown, area, 8.0 * scale, ink.surface, ink.line, scale.round());
        let at = (area.x as f32 + pad, area.y as f32 + over);
        ink.fonts.draw(&mut self.shown, words, at, size, ink.words);
        area
    }

    /// The pixels around the pointer, enlarged, with the one under it marked.
    fn magnifier(&mut self, select: &Select, screen: Area, scale: f32) -> Area {
        let large = (LARGE * scale).round() as i32;
        let side = SHOWN * large;
        let away = (AWAY * scale) as i32;
        let (x, y) = select.pointer;
        // On the pointer's other side where there's no room.
        let beside = |at: i32, end: i32| if at + away + side + away / 2 <= end { at + away } else { at - away - side };
        let area = Area {
            x: beside(x, screen.right()),
            y: beside(y, screen.bottom()),
            width: side as u32,
            height: side as u32,
        };
        let area = kept_on(area, screen, 0);
        let (radius, ink) = (12.0 * scale, self.ink.clone());
        for py in 0..side {
            for px in 0..side {
                let (sx, sy) = (x + px / large - SHOWN / 2, y + py / large - SHOWN / 2);
                let inside = self.bright.area().contains((sx, sy));
                let mut color = if inside { self.bright.pixel(sx as u32, sy as u32) } else { [0; 4] };
                color[3] = 255;
                let (to_x, to_y) = (area.x + px, area.y + py);
                blend(&mut self.shown, to_x, to_y, color, 0.5 - from_edge(area, radius, to_x, to_y));
            }
        }
        plate(&mut self.shown, area, radius, [0; 4], ink.line, scale.round());
        let middle = SHOWN / 2 * large;
        // A line across and one down through the pixel under the pointer, up to the frame on both sides.
        let (wide, frame) = ((scale * 2.0).round() as i32, scale.round() as i32);
        let start = middle + (large - wide) / 2;
        let near = middle - large / 2..middle + large + large / 2;
        for along in (frame..side - frame).filter(|along| !near.contains(along)) {
            for across in start..start + wide {
                blend(&mut self.shown, area.x + along, area.y + across, ink.accent, 0.8);
                blend(&mut self.shown, area.x + across, area.y + along, ink.accent, 0.8);
            }
        }
        // The pixel under the pointer: a light line in a dark one, which shows on any color.
        let one = Area { x: area.x + middle, y: area.y + middle, width: large as u32, height: large as u32 };
        outline(&mut self.shown, grown(one, 2), [0, 0, 0, 255], 0.7);
        outline(&mut self.shown, grown(one, 1), [255; 4], 1.0);
        area
    }

    /// Draws `select` as it is now; gives the part of the picture that changed. `scale` is that of the pointer's
    /// screen, 1 at 100%.
    pub fn draw(&mut self, select: &Select, scale: f32) -> Area {
        let mut changed = std::mem::take(&mut self.drawn);
        for area in &changed {
            copy(&self.dim, &mut self.shown, *area);
        }
        let screen = select.screen();
        let thin = scale.round().max(1.0) as i32;
        let mut now = Vec::new();
        if let Some(marked) = select.marked().and_then(|marked| marked.within(self.bright.area())) {
            copy(&self.bright, &mut self.shown, marked);
            // Outside the marked part, so not a pixel of it is hidden.
            for by in 1..=2 * thin {
                outline(&mut self.shown, grown(marked, by), self.ink.accent, 1.0);
            }
            now.push(grown(marked, 2 * thin));
        }
        if !select.windows_only {
            now.push(self.magnifier(select, screen, scale));
        }
        if let Some(marked) = select.marked().and_then(|marked| marked.within(self.bright.area())) {
            let words = format!("{} × {}", marked.width, marked.height);
            let high = self.ink.fonts.measure(&words, TEXT * scale).1 + (10.0 + GAP) * scale;
            let over = marked.y as f32 - high;
            // Over the mark, or inside it when it reaches the screen's top.
            let y = if over > screen.y as f32 { over } else { marked.y as f32 + GAP * scale };
            now.push(self.label(&words, (marked.x as f32, y), false, screen, scale));
        }
        if select.from.is_none() {
            let words = if select.windows_only { HINT_WINDOW } else { HINT_AREA };
            let at = (screen.x as f32 + screen.width as f32 / 2.0, screen.bottom() as f32 - 72.0 * scale);
            now.push(self.label(words, at, true, screen, scale));
        }
        changed.extend(&now);
        self.drawn = now;
        let all = changed.into_iter().filter_map(|area| area.within(self.shown.area()));
        let all = all.reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            let (right, bottom) = (a.right().max(b.right()), a.bottom().max(b.bottom()));
            Area { x, y, width: right.abs_diff(x), height: bottom.abs_diff(y) }
        });
        all.unwrap_or_default()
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
        assert_eq!(paint.into_picture(), desktop, "the picture itself never changes");
    }

    #[test]
    fn what_was_drawn_before_is_gone_after_the_next_draw() {
        let desktop = desktop(1200, 800);
        let mut select = select(&desktop, false);
        let mut paint = Paint::new(desktop.clone(), Ink::new(true));
        select.hear(Input::Press);
        for at in [(700, 700), (20, 30), (640, 420), (1199, 799)] {
            select.hear(Input::Move(at));
            let before = paint.shown.clone();
            let changed = paint.draw(&select, 1.5);
            let mut fresh = Paint::new(desktop.clone(), Ink::new(true));
            fresh.draw(&select, 1.5);
            assert_eq!(paint.shown, fresh.shown, "{at:?}");
            let differs = |x, y| before.pixel(x, y) != paint.shown.pixel(x, y);
            let missed = (0..800).any(|y| (0..1200).any(|x| differs(x, y) && !changed.contains((x as i32, y as i32))));
            assert!(!missed, "all that changed is told");
        }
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
                let mut shown = paint.shown;
                shown.rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
                let png = shown.encode(broshot_core::picture::Format::Png, 90).unwrap();
                std::fs::write(folder.join(format!("select-{name}-{step}.png")), png).unwrap();
            }
        }
    }
}
