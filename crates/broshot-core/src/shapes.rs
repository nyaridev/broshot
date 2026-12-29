//! Shapes: a mark as a line through points, drawn as thick as asked and filled if it's closed. All of a mark is gathered
//! first and laid on the picture once, so one that's see-through isn't darker where it crosses itself.

// ── Imports ───────────────────────────────
use std::f32::consts::TAU;

use crate::Picture;
use crate::edit::Point;
use crate::text::blend;

// ── Constants ─────────────────────────────
/// Into how many lines a circle is cut: on the largest picture no corner of it shows.
const ROUND: usize = 128;
/// Into how many lines each bend of a drawn line is cut.
const BEND: usize = 4;
/// How thick the edge of a filled shape is. It smooths what's filled row by row.
const EDGE: f32 = 2.0;

// ── Types ─────────────────────────────────
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Box,
    Circle,
    Triangle,
    Diamond,
    Line,
}

/// How much of each pixel a mark covers, in the part of the picture it's in.
struct Cover {
    left: i32,
    top: i32,
    width: usize,
    share: Vec<f32>,
}

// ── Private helpers ───────────────────────
impl Cover {
    /// Nothing yet, with room for a line `half` a line around the points.
    fn new(picture: &Picture, points: &[Point], half: f32) -> Cover {
        let [left, top, right, bottom] = bounds(points);
        let room = |at: f32, most: u32| at.clamp(0.0, most as f32) as i32;
        let (left, top) = (room(left - half - 1.0, picture.width), room(top - half - 1.0, picture.height));
        let (right, bottom) = (room(right + half + 2.0, picture.width), room(bottom + half + 2.0, picture.height));
        let width = (right - left) as usize;
        Cover { left, top, width, share: vec![0.0; width * (bottom - top) as usize] }
    }

    /// The pixels of a row whose middles are between two places, each with that middle.
    fn row(&mut self, row: usize, from: f32, to: f32) -> impl Iterator<Item = (f32, &mut f32)> {
        let at = |x: f32| (x - 0.5 - self.left as f32).ceil().clamp(0.0, self.width as f32) as usize;
        let (first, end) = (at(from), at(to).max(at(from)));
        let start = self.left as f32 + first as f32 + 0.5;
        let pixels = &mut self.share[row * self.width..][first..end];
        pixels.iter_mut().enumerate().map(move |(at, share)| (start + at as f32, share))
    }

    fn rows(&self) -> impl Iterator<Item = (usize, f32)> + use<> {
        let top = self.top as f32 + 0.5;
        (0..self.share.len() / self.width.max(1)).map(move |row| (row, top + row as f32))
    }

    /// Adds a line with round ends. Only the pixels along it are looked at, however far across the picture it goes.
    fn line(&mut self, a: Point, b: Point, half: f32) {
        let reach = half + 0.5;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        for (row, y) in self.rows() {
            if y < a.1.min(b.1) - reach || y > a.1.max(b.1) + reach {
                continue;
            }
            // Where the line is while it's near enough to this row.
            let along = |y: f32| if dy == 0.0 { 0.0 } else { ((y - a.1) / dy).clamp(0.0, 1.0) };
            let (one, other) = if dy.abs() < 0.01 { (0.0, 1.0) } else { (along(y - reach), along(y + reach)) };
            let (one, other) = (a.0 + one * dx, a.0 + other * dx);
            for (x, share) in self.row(row, one.min(other) - reach, one.max(other) + reach) {
                *share = share.max((0.5 + half - from_line((x, y), a, b)).clamp(0.0, 1.0));
            }
        }
    }

    /// Adds what's inside a closed line without a dent: each row from its first crossing to its last.
    fn inside(&mut self, points: &[Point]) {
        for (row, y) in self.rows() {
            let (from, to) = crossings(points, y).fold((f32::MAX, f32::MIN), |(from, to), x| (from.min(x), to.max(x)));
            if from < to {
                self.row(row, from, to).for_each(|(_, share)| *share = 1.0);
            }
        }
    }
}

/// Where a line through points crosses a height.
fn crossings(points: &[Point], y: f32) -> impl Iterator<Item = f32> {
    points.windows(2).filter(move |ends| (ends[0].1 > y) != (ends[1].1 > y)).map(move |ends| {
        let (a, b) = (ends[0], ends[1]);
        a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0)
    })
}

/// A drawn line without its corners: it bends at each point the pointer was seen at, from halfway to halfway.
fn smooth(points: &[Point]) -> Vec<Point> {
    let halfway = |a: Point, b: Point| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let mut line: Vec<Point> = points.first().copied().into_iter().collect();
    for three in points.windows(3) {
        let (from, by, to) = (line[line.len() - 1], three[1], halfway(three[1], three[2]));
        line.extend((1..=BEND).map(|step| {
            let t = step as f32 / BEND as f32;
            let mix = |a: f32, b: f32, c: f32| (1.0 - t) * (1.0 - t) * a + 2.0 * (1.0 - t) * t * b + t * t * c;
            (mix(from.0, by.0, to.0), mix(from.1, by.1, to.1))
        }));
    }
    line.extend(points.last());
    line
}

fn lay(picture: &mut Picture, line: &[Point], width: f32, filled: bool, color: [u8; 4]) {
    let half = if filled { EDGE } else { width } / 2.0;
    let mut cover = Cover::new(picture, line, half);
    if filled {
        cover.inside(line);
    }
    line.windows(2).for_each(|ends| cover.line(ends[0], ends[1], half));
    for (at, share) in cover.share.iter().enumerate().filter(|(_, share)| **share > 0.0) {
        let (x, y) = (at % cover.width, at / cover.width);
        blend(picture, cover.left + x as i32, cover.top + y as i32, color, *share);
    }
}

// ── Public API ────────────────────────────
impl Shape {
    /// It has an inside, which can be filled.
    pub fn closed(self) -> bool {
        self != Shape::Line
    }

    /// Its line between two corners; a closed one ends where it began.
    pub(crate) fn line(self, from: Point, to: Point) -> Vec<Point> {
        let [left, top, right, bottom] = bounds(&[from, to]);
        let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
        match self {
            Shape::Box => vec![(left, top), (right, top), (right, bottom), (left, bottom), (left, top)],
            Shape::Circle => {
                let at = |step: usize| (step % ROUND) as f32 / ROUND as f32 * TAU;
                let point = |turn: f32| (x + (right - x) * turn.cos(), y + (bottom - y) * turn.sin());
                (0..=ROUND).map(|step| point(at(step))).collect()
            }
            Shape::Triangle => vec![(x, top), (right, bottom), (left, bottom), (x, top)],
            Shape::Diamond => vec![(x, top), (right, y), (x, bottom), (left, y), (x, top)],
            Shape::Line => vec![from, to],
        }
    }

    /// Draws it between two corners; `filled` counts for closed ones.
    pub(crate) fn draw(
        self,
        picture: &mut Picture,
        (from, to): (Point, Point),
        width: f32,
        filled: bool,
        color: [u8; 4],
    ) {
        lay(picture, &self.line(from, to), width, filled && self.closed(), color);
    }
}

/// Draws what the pointer drew.
pub(crate) fn pen(picture: &mut Picture, points: &[Point], width: f32, color: [u8; 4]) {
    lay(picture, &smooth(points), width, false, color);
}

/// How far a point is from a line between two others.
pub(crate) fn from_line(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let along = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(f32::EPSILON);
    let along = along.clamp(0.0, 1.0);
    (p.0 - a.0 - along * dx).hypot(p.1 - a.1 - along * dy)
}

/// How far a point is from a line through many.
pub(crate) fn from_points(p: Point, points: &[Point]) -> f32 {
    points.windows(2).map(|ends| from_line(p, ends[0], ends[1])).fold(f32::MAX, f32::min)
}

/// Whether a closed line has the point in it.
pub(crate) fn holds(points: &[Point], p: Point) -> bool {
    crossings(points, p.1).filter(|x| *x > p.0).count() % 2 == 1
}

/// Left, top, right and bottom of some points; nothing at the corner for none.
pub(crate) fn bounds(points: &[Point]) -> [f32; 4] {
    let Some(&(x, y)) = points.first() else { return [0.0; 4] };
    let grow = |[left, top, right, bottom]: [f32; 4], at: &Point| {
        [left.min(at.0), top.min(at.1), right.max(at.0), bottom.max(at.1)]
    };
    points.iter().fold([x, y, x, y], grow)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const WHITE: [u8; 4] = [255; 4];
    const ALL: [Shape; 5] = [Shape::Box, Shape::Circle, Shape::Triangle, Shape::Diamond, Shape::Line];

    fn drawn(shape: Shape, filled: bool, color: [u8; 4]) -> Picture {
        let mut picture = Picture::filled(100, 100, WHITE);
        // From the lower right, as a drag can go any way.
        shape.draw(&mut picture, ((90.0, 80.0), (10.0, 20.0)), 4.0, filled, color);
        picture
    }

    #[test]
    fn a_shape_is_empty_or_filled_and_stays_between_its_corners() {
        for shape in ALL.into_iter().filter(|shape| shape.closed()) {
            let (empty, full) = (drawn(shape, false, RED), drawn(shape, true, RED));
            assert_eq!((empty.pixel(50, 55), full.pixel(50, 55)), (WHITE, RED), "{shape:?}");
            for picture in [&empty, &full] {
                for (x, y) in [(5, 50), (95, 50), (50, 14), (50, 86)] {
                    assert_eq!(picture.pixel(x, y), WHITE, "{shape:?} at {x}, {y}");
                }
            }
            // Its lowest point, or line, is on the edge of what was dragged.
            assert_eq!(empty.pixel(50, 79), RED, "{shape:?}");
        }
        // How much of the 80 × 60 box each fills.
        let area = |shape| drawn(shape, true, RED).rgba.as_chunks::<4>().0.iter().filter(|one| one[1] < 128).count();
        for (shape, share) in [(Shape::Box, 1.0), (Shape::Circle, 0.785), (Shape::Triangle, 0.5), (Shape::Diamond, 0.5)]
        {
            let (got, wanted) = (area(shape) as f32, 4800.0 * share);
            // The edge is a pixel wider all around.
            assert!(got > wanted - 20.0 && got < wanted + 320.0, "{shape:?}: {got} for {wanted}");
        }
    }

    #[test]
    fn a_line_goes_from_corner_to_corner_and_has_nothing_to_fill() {
        let line = drawn(Shape::Line, true, RED);
        assert_eq!((line.pixel(50, 50), line.pixel(12, 21), line.pixel(88, 78)), (RED, RED, RED));
        assert_eq!((line.pixel(50, 40), line.pixel(88, 22)), (WHITE, WHITE));
    }

    #[test]
    fn a_drawn_line_is_as_dark_where_it_crosses_itself() {
        let mut picture = Picture::filled(100, 100, WHITE);
        let points = [(10.0, 50.0), (90.0, 50.0), (90.0, 90.0), (50.0, 90.0), (50.0, 10.0)];
        pen(&mut picture, &points, 8.0, [255, 0, 0, 100]);
        let once = picture.pixel(25, 50);
        assert!(once != WHITE && once != RED);
        assert_eq!(picture.pixel(50, 50), once);
        // A line that leaves the picture, and one that's a single point.
        pen(&mut picture, &[(-50.0, -50.0), (500.0, 20.0)], 8.0, RED);
        pen(&mut picture, &[(-50.0, -50.0)], 8.0, RED);
        pen(&mut picture, &[], 8.0, RED);
    }

    #[test]
    fn a_closed_line_knows_what_is_in_it() {
        let circle = Shape::Circle.line((10.0, 10.0), (90.0, 90.0));
        assert!(holds(&circle, (50.0, 50.0)) && !holds(&circle, (14.0, 14.0)));
        assert!((from_points((50.0, 50.0), &circle) - 40.0).abs() < 0.1);
    }
}
