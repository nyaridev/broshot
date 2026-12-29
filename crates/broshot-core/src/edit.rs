//! Edit: marks on a screenshot, and the picture they make. The marks are kept apart from the pixels until it's saved, so
//! every step can be undone; the saved picture has them drawn in, and what a blur covers is gone from it for good.

// ── Imports ───────────────────────────────
use crate::shapes::{self, Shape, from_line};
use crate::text::{Fonts, blend};
use crate::{Area, Picture};

// ── Constants ─────────────────────────────
/// A blur averages squares of a third of the area's shorter side, between these many pixels: a line of text is never
/// more than three squares high, which leaves no letter to guess.
const BLUR: (f32, f32) = (16.0, 48.0);
/// How many steps can be undone.
const STEPS: usize = 200;

// ── Types ─────────────────────────────────
pub type Point = (f32, f32);

/// Something drawn on the picture, in the original's pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Arrow {
        from: Point,
        to: Point,
        color: [u8; 4],
        width: f32,
    },
    Shape {
        shape: Shape,
        from: Point,
        to: Point,
        color: [u8; 4],
        width: f32,
        filled: bool,
    },
    /// A line drawn by hand, through the points the pointer was seen at.
    Pen {
        points: Vec<Point>,
        color: [u8; 4],
        width: f32,
    },
    Text {
        at: Point,
        words: String,
        color: [u8; 4],
        size: f32,
    },
    Blur {
        from: Point,
        to: Point,
    },
}

/// The marks and the crop as they are now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub marks: Vec<Mark>,
    /// The part that stays; none for all of it.
    pub crop: Option<Area>,
}

/// The marks with what they were before each step.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub now: Marks,
    before: Vec<Marks>,
    undone: Vec<Marks>,
}

// ── Private helpers ───────────────────────
fn boxed(from: Point, to: Point) -> [f32; 4] {
    [from.0.min(to.0), from.1.min(to.1), from.0.max(to.0), from.1.max(to.1)]
}

/// How much of a pixel is inside a shape whose edge is `away` pixels off, minus being inside.
fn inside(away: f32) -> f32 {
    (0.5 - away).clamp(0.0, 1.0)
}

/// Draws every pixel in `bounds` that `away` puts in the shape.
fn shape(picture: &mut Picture, bounds: [f32; 4], color: [u8; 4], away: impl Fn(Point) -> f32) {
    let room = |at: f32, most: u32| at.clamp(0.0, most as f32) as i32;
    let (left, right) = (room(bounds[0] - 1.0, picture.width), room(bounds[2] + 2.0, picture.width));
    for y in room(bounds[1] - 1.0, picture.height)..room(bounds[3] + 2.0, picture.height) {
        for x in left..right {
            let share = inside(away((x as f32 + 0.5, y as f32 + 0.5)));
            if share > 0.0 {
                blend(picture, x, y, color, share);
            }
        }
    }
}

/// An arrow as one shape: a line that ends in a triangle whose tip is at `to`.
fn arrow(picture: &mut Picture, from: Point, to: Point, color: [u8; 4], width: f32) {
    let long = (to.0 - from.0).hypot(to.1 - from.1);
    if long < 1.0 {
        return;
    }
    let along = ((to.0 - from.0) / long, (to.1 - from.1) / long);
    let head = (width * 4.0).min(long);
    let half = head * 0.5;
    // The line stops inside the head, so its round end doesn't show past it.
    let neck = (to.0 - along.0 * head * 0.8, to.1 - along.1 * head * 0.8);
    let bounds = boxed(from, to);
    let grown = [bounds[0] - half, bounds[1] - half, bounds[2] + half, bounds[3] + half];
    shape(picture, grown, color, |p| {
        let line = from_line(p, from, neck) - width / 2.0;
        // Seen from the tip: how far back, and how far to a side.
        let (dx, dy) = (to.0 - p.0, to.1 - p.1);
        let (back, side) = (dx * along.0 + dy * along.1, (dx * along.1 - dy * along.0).abs());
        let slope = half / head;
        let triangle = ((side - back * slope) / slope.hypot(1.0)).max(back - head);
        line.min(triangle)
    });
}

/// Fills an area with squares of its own average colors. Nothing smaller than a square is left in the picture.
fn blur(picture: &mut Picture, area: Area, square: u32) {
    let Some(area) = area.within(picture.area()) else { return };
    let square = square.max(1) as usize;
    let stride = picture.width as usize * 4;
    for top in (area.y as usize..area.bottom() as usize).step_by(square) {
        for left in (area.x as usize..area.right() as usize).step_by(square) {
            let rows = top..(top + square).min(area.bottom() as usize);
            let columns = left * 4..(left + square).min(area.right() as usize) * 4;
            let (mut sums, mut count) = ([0_u32; 3], 0);
            for y in rows.clone() {
                for pixel in picture.rgba[y * stride..][columns.clone()].as_chunks::<4>().0 {
                    (0..3).for_each(|channel| sums[channel] += u32::from(pixel[channel]));
                    count += 1;
                }
            }
            let color = sums.map(|sum| (sum / count) as u8);
            for y in rows {
                for pixel in picture.rgba[y * stride..][columns.clone()].as_chunks_mut::<4>().0 {
                    pixel[..3].copy_from_slice(&color);
                }
            }
        }
    }
}

// ── Public API ────────────────────────────
impl Mark {
    /// The same mark on a picture `share` as large.
    fn scaled(&self, share: f32) -> Mark {
        let at = |p: Point| (p.0 * share, p.1 * share);
        match self.clone() {
            Mark::Arrow { from, to, color, width } => {
                Mark::Arrow { from: at(from), to: at(to), color, width: (width * share).max(1.0) }
            }
            Mark::Shape { shape, from, to, color, width, filled } => {
                Mark::Shape { shape, from: at(from), to: at(to), color, width: (width * share).max(1.0), filled }
            }
            Mark::Pen { points, color, width } => {
                let points = points.into_iter().map(at).collect();
                Mark::Pen { points, color, width: (width * share).max(1.0) }
            }
            Mark::Text { at: from, words, color, size } => {
                Mark::Text { at: at(from), words, color, size: size * share }
            }
            Mark::Blur { from, to } => Mark::Blur { from: at(from), to: at(to) },
        }
    }

    /// The mark moved by this much.
    pub fn moved(&self, by: Point) -> Mark {
        let at = |p: Point| (p.0 + by.0, p.1 + by.1);
        match self.clone() {
            Mark::Arrow { from, to, color, width } => Mark::Arrow { from: at(from), to: at(to), color, width },
            Mark::Shape { shape, from, to, color, width, filled } => {
                Mark::Shape { shape, from: at(from), to: at(to), color, width, filled }
            }
            Mark::Pen { points, color, width } => {
                Mark::Pen { points: points.into_iter().map(at).collect(), color, width }
            }
            Mark::Text { at: from, words, color, size } => Mark::Text { at: at(from), words, color, size },
            Mark::Blur { from, to } => Mark::Blur { from: at(from), to: at(to) },
        }
    }

    /// Left, top, right and bottom of what it covers.
    pub fn bounds(&self, fonts: &Fonts) -> [f32; 4] {
        match self {
            Mark::Arrow { from, to, width, .. } => {
                let ([left, top, right, bottom], half) = (boxed(*from, *to), width * 2.0);
                [left - half, top - half, right + half, bottom + half]
            }
            Mark::Shape { from, to, .. } | Mark::Blur { from, to } => boxed(*from, *to),
            Mark::Pen { points, .. } => shapes::bounds(points),
            Mark::Text { at, words, size, .. } => {
                let (width, height) = fonts.measure(words, *size);
                [at.0, at.1, at.0 + width, at.1 + height]
            }
        }
    }

    /// Whether a press at `p` means this mark, `reach` pixels of slack around it.
    pub fn hit(&self, p: Point, fonts: &Fonts, reach: f32) -> bool {
        let [left, top, right, bottom] = self.bounds(fonts);
        let near = p.0 >= left - reach && p.1 >= top - reach && p.0 <= right + reach && p.1 <= bottom + reach;
        match self {
            Mark::Arrow { from, to, width, .. } => from_line(p, *from, *to) <= width * 1.5 + reach,
            // Of an empty one only its line: what's in it can have marks of its own.
            Mark::Shape { shape, from, to, width, filled, .. } => {
                let line = shape.line(*from, *to);
                let within = *filled && shape.closed() && shapes::holds(&line, p);
                within || shapes::from_points(p, &line) <= width / 2.0 + reach
            }
            Mark::Pen { points, width, .. } => shapes::from_points(p, points) <= width / 2.0 + reach,
            _ => near,
        }
    }
}

impl Marks {
    /// The picture with the marks drawn in, `share` as large as the original; `base` is the original at that size.
    /// The crop isn't applied: the editor shows what it leaves out.
    pub fn draw(&self, base: &Picture, fonts: &Fonts, share: f32) -> Picture {
        let mut picture = base.clone();
        // A blur never hides a mark, whichever came first.
        for mark in &self.marks {
            let Mark::Blur { from, to } = mark else { continue };
            let [left, top, right, bottom] = boxed(*from, *to);
            let square = ((right - left).min(bottom - top) / 3.0).clamp(BLUR.0, BLUR.1);
            let [left, top, right, bottom] = [left, top, right, bottom].map(|at| at * share);
            // Whole pixels, and none at the edge left half covered.
            let from = (left.floor() as i32, top.floor() as i32);
            let area = Area::between(from, (right.ceil() as i32 - 1, bottom.ceil() as i32 - 1));
            blur(&mut picture, area, (square * share).round() as u32);
        }
        for mark in &self.marks {
            match mark.scaled(share) {
                Mark::Arrow { from, to, color, width } => arrow(&mut picture, from, to, color, width),
                Mark::Shape { shape, from, to, color, width, filled } => {
                    shape.draw(&mut picture, (from, to), width, filled, color);
                }
                Mark::Pen { points, color, width } => shapes::pen(&mut picture, &points, width, color),
                Mark::Text { at, words, color, size } => fonts.draw(&mut picture, &words, at, size, color),
                Mark::Blur { .. } => {}
            }
        }
        picture
    }

    /// The picture as it's saved: all marks drawn in, and only the part the crop keeps.
    pub fn finish(&self, original: &Picture, fonts: &Fonts) -> Picture {
        let drawn = self.draw(original, fonts, 1.0);
        self.crop.and_then(|crop| drawn.crop(crop)).unwrap_or(drawn)
    }
}

impl History {
    /// Makes a change that can be undone; one that changes nothing isn't a step.
    pub fn change(&mut self, change: impl FnOnce(&mut Marks)) {
        let mut next = self.now.clone();
        change(&mut next);
        if next == self.now {
            return;
        }
        self.before.push(std::mem::replace(&mut self.now, next));
        self.undone.clear();
        if self.before.len() > STEPS {
            self.before.remove(0);
        }
    }

    pub fn undo(&mut self) {
        if let Some(before) = self.before.pop() {
            self.undone.push(std::mem::replace(&mut self.now, before));
        }
    }

    pub fn redo(&mut self) {
        if let Some(undone) = self.undone.pop() {
            self.before.push(std::mem::replace(&mut self.now, undone));
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const WHITE: [u8; 4] = [255; 4];

    fn fonts() -> Fonts {
        Fonts::new(Vec::new(), 400.0)
    }

    fn drawn(mark: Mark) -> Picture {
        Marks { marks: vec![mark], crop: None }.finish(&Picture::filled(100, 100, WHITE), &fonts())
    }

    fn boxed(filled: bool) -> Mark {
        Mark::Shape { shape: Shape::Box, from: (80.0, 70.0), to: (20.0, 30.0), color: RED, width: 4.0, filled }
    }

    #[test]
    fn a_filled_shape_is_picked_by_its_inside_and_an_empty_one_by_its_line() {
        let hit = |filled: bool, p: Point| boxed(filled).hit(p, &fonts(), 3.0);
        assert!(hit(false, (21.0, 50.0)) && !hit(false, (50.0, 50.0)));
        assert!(hit(true, (50.0, 50.0)) && !hit(true, (10.0, 50.0)));
        let pen = Mark::Pen { points: vec![(10.0, 10.0), (50.0, 10.0), (50.0, 50.0)], color: RED, width: 4.0 };
        assert!(pen.hit((30.0, 12.0), &fonts(), 3.0) && !pen.hit((20.0, 40.0), &fonts(), 3.0));
        assert_eq!(pen.moved((5.0, 1.0)).bounds(&fonts()), [15.0, 11.0, 55.0, 51.0]);
    }

    #[test]
    fn a_box_leaves_its_inside_alone() {
        let picture = drawn(boxed(false));
        assert_eq!((picture.pixel(20, 50), picture.pixel(50, 69)), (RED, RED));
        assert_eq!((picture.pixel(50, 50), picture.pixel(10, 50)), (WHITE, WHITE));
    }

    #[test]
    fn an_arrow_is_widest_at_its_head_and_ends_at_its_tip() {
        let picture = drawn(Mark::Arrow { from: (10.0, 50.0), to: (90.0, 50.0), color: RED, width: 6.0 });
        let wide = |x| (0..100).filter(|y| picture.pixel(x, *y) != WHITE).count();
        assert!((6..=7).contains(&wide(30)), "{}", wide(30));
        assert!(wide(68) > 18 && wide(88) < 4, "{} {}", wide(68), wide(88));
        assert_eq!(wide(92), 0);
        let nothing = drawn(Mark::Arrow { from: (10.0, 50.0), to: (10.0, 50.0), color: RED, width: 6.0 });
        assert_eq!(nothing, Picture::filled(100, 100, WHITE));
    }

    #[test]
    fn what_a_blur_covers_is_gone_from_the_saved_picture() {
        // Two pictures that differ only under the blur, by which half of each square is dark.
        let striped = |turned: bool| {
            let mut picture = Picture::filled(96, 64, WHITE);
            for y in 16..48_usize {
                for x in 16..80_usize {
                    if (x % 2 == 0) != turned {
                        picture.rgba[(y * 96 + x) * 4..][..3].fill(0);
                    }
                }
            }
            picture
        };
        let marks = Marks { marks: vec![Mark::Blur { from: (16.0, 16.0), to: (80.0, 48.0) }], crop: None };
        let [one, two] = [false, true].map(|turned| marks.finish(&striped(turned), &fonts()));
        assert_eq!(one, two, "nothing in the file tells them apart");
        assert_eq!(one.pixel(40, 30), [127, 127, 127, 255]);
        assert_eq!(one.pixel(15, 30), WHITE);
        // Edges between pixels cover both.
        let half = Marks { marks: vec![Mark::Blur { from: (15.5, 15.5), to: (80.5, 48.5) }], crop: None };
        assert!(half.finish(&striped(false), &fonts()).pixel(16, 16) != striped(false).pixel(16, 16));
    }

    #[test]
    fn the_crop_only_counts_once_its_saved() {
        let crop = Area { x: 10, y: 20, width: 30, height: 40 };
        let marks = Marks { marks: Vec::new(), crop: Some(crop) };
        let base = Picture::filled(100, 100, WHITE);
        assert_eq!(marks.draw(&base, &fonts(), 1.0).width, 100);
        let saved = marks.finish(&base, &fonts());
        assert_eq!((saved.width, saved.height), (30, 40));
    }

    #[test]
    fn steps_go_back_and_forth() {
        let mut history = History::default();
        let mark = |x| Mark::Blur { from: (x, 0.0), to: (9.0, 9.0) };
        history.change(|marks| marks.marks.push(mark(1.0)));
        history.change(|marks| marks.marks.push(mark(2.0)));
        history.change(|_| {});
        history.undo();
        assert_eq!((history.now.marks.len(), history.can_undo(), history.can_redo()), (1, true, true));
        history.redo();
        assert_eq!(history.now.marks.len(), 2);
        history.undo();
        history.change(|marks| marks.crop = Some(Area::default()));
        assert!(!history.can_redo(), "a new step takes the place of the undone ones");
        (0..9).for_each(|_| history.undo());
        assert_eq!(history.now, Marks::default());
    }

    #[test]
    fn a_press_finds_the_mark_it_means() {
        let (fonts, at) = (fonts(), |x, y| (x, y));
        let arrow = Mark::Arrow { from: at(0.0, 0.0), to: at(100.0, 100.0), color: RED, width: 4.0 };
        assert!(arrow.hit((50.0, 52.0), &fonts, 2.0) && !arrow.hit((80.0, 20.0), &fonts, 2.0));
        let (shape, filled) = (Shape::Box, false);
        let frame = Mark::Shape { shape, from: at(10.0, 10.0), to: at(90.0, 90.0), color: RED, width: 4.0, filled };
        assert!(frame.hit((10.0, 50.0), &fonts, 2.0) && !frame.hit((50.0, 50.0), &fonts, 2.0));
        assert!(Mark::Blur { from: at(10.0, 10.0), to: at(90.0, 90.0) }.hit((50.0, 50.0), &fonts, 0.0));
        assert_eq!(frame.moved((5.0, -5.0)).bounds(&fonts), [15.0, 5.0, 95.0, 85.0]);
    }
}
