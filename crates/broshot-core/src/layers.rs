//! Layers: copies, dims and covers parts of a picture as large as a desktop, many times a second while something is
//! selected on it. What's small and drawn again and again is drawn once, as a `Sprite`.

// ── Imports ───────────────────────────────
use crate::{Area, Picture};

// ── Private helpers ───────────────────────
/// Changes the rows of `part` of `to` with those of `from`, a picture of the same size.
fn rows(from: &Picture, to: &mut Picture, part: Area, each: impl Fn(&[u8], &mut [u8])) {
    let Some(part) = part.within(to.area()) else { return };
    let (stride, left, long) = (to.width as usize * 4, part.x as usize * 4, part.width as usize * 4);
    for y in part.y as usize..part.bottom() as usize {
        let at = y * stride + left;
        each(&from.rgba[at..at + long], &mut to.rgba[at..at + long]);
    }
}

/// `share` of the light, of 256.
fn darken(from: &[u8], to: &mut [u8], share: u16) {
    for (from, to) in from.iter().zip(to) {
        *to = ((u16::from(*from) * share) >> 8) as u8;
    }
}

// ── Public API ────────────────────────────
/// Blue, green, red to red, green, blue, or back.
pub fn upright(mut picture: Picture) -> Picture {
    picture.rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    picture
}

pub fn copy(from: &Picture, to: &mut Picture, part: Area) {
    rows(from, to, part, |from, to| to.copy_from_slice(from));
}

/// Copies a part with `share` of its light, of 256.
pub fn dim(from: &Picture, to: &mut Picture, part: Area, share: u16) {
    rows(from, to, part, |from, to| darken(from, to, share));
}

/// All of a picture with `share` of its light. On one thread: more would each wait for a turn to begin on a busy PC,
/// longer than all of it takes.
pub fn dimmed(from: &Picture, share: u16) -> Picture {
    let mut to = Picture::new(from.width, from.height, vec![0; from.rgba.len()]);
    dim(from, &mut to, from.area(), share);
    to
}

pub fn fill(to: &mut Picture, part: Area, color: [u8; 4]) {
    let Some(part) = part.within(to.area()) else { return };
    let (stride, left, long) = (to.width as usize * 4, part.x as usize * 4, part.width as usize * 4);
    for y in part.y as usize..part.bottom() as usize {
        let at = y * stride + left;
        to.rgba[at..at + long].as_chunks_mut::<4>().0.fill(color);
    }
}

/// `color` over `under`, `solid` of it from 0 to 255; the color has that share taken already.
fn over(under: [u8; 4], color: [u8; 4], solid: u8) -> [u8; 4] {
    let left = 255 - u16::from(solid);
    std::array::from_fn(|at| {
        // Divided by 255, exactly.
        let under = u16::from(under[at]) * left + 128;
        color[at].saturating_add(((under + (under >> 8)) >> 8) as u8)
    })
}

/// A small picture that lets through what's under it. It has its own drawing's exact look on any ground.
pub struct Sprite {
    pub width: u32,
    pub height: u32,
    /// Each pixel's color, its share taken already, and in the last place how solid it is.
    pixels: Vec<[u8; 4]>,
}

impl Sprite {
    /// What `draw` draws on a picture of this size.
    pub fn new(width: u32, height: u32, draw: impl Fn(&mut Picture)) -> Sprite {
        // On black only its own light is left, and on white what it lets through adds to that.
        let on = |ground: u8| {
            let mut picture = Picture::filled(width, height, [ground; 4]);
            draw(&mut picture);
            picture
        };
        let (black, white) = (on(0), on(255));
        let pixels = black.rgba.as_chunks::<4>().0.iter().zip(white.rgba.as_chunks::<4>().0);
        let pixels = pixels.map(|(black, white)| {
            let through = (0..3).map(|at| white[at].saturating_sub(black[at])).min().unwrap_or(0);
            [black[0], black[1], black[2], 255 - through]
        });
        Sprite { width, height, pixels: pixels.collect() }
    }

    /// Lays the sprite over `to` with its top left at `at`, but only on `part`.
    pub fn lay(&self, to: &mut Picture, (left, top): (i32, i32), part: Area) {
        let own = Area { x: left, y: top, width: self.width, height: self.height };
        let Some(part) = own.within(part).and_then(|part| part.within(to.area())) else { return };
        let stride = to.width as usize;
        for y in part.y..part.bottom() {
            let from = (y - top) as usize * self.width as usize + (part.x - left) as usize;
            let at = (y as usize * stride + part.x as usize) * 4;
            let under = to.rgba[at..at + part.width as usize * 4].as_chunks_mut::<4>().0;
            for (under, own) in under.iter_mut().zip(&self.pixels[from..]) {
                match own[3] {
                    0 => {}
                    255 => *under = *own,
                    solid => *under = over(*under, *own, solid),
                }
            }
        }
    }
}

/// Pixels of a picture enlarged `large` times, in a shape: `mask` says how solid each place of it is.
pub struct Lens<'a> {
    pub from: &'a Picture,
    /// The pixel in its top left corner. What's outside the picture is black.
    pub at: (i32, i32),
    pub large: u32,
    pub mask: &'a [u8],
    pub side: u32,
}

impl Lens<'_> {
    /// Lays it over `to` with its top left at `at`, but only on `part`.
    pub fn lay(&self, to: &mut Picture, (left, top): (i32, i32), part: Area) {
        let own = Area { x: left, y: top, width: self.side, height: self.side };
        let Some(part) = own.within(part).and_then(|part| part.within(to.area())) else { return };
        let (stride, side, large) = (to.width as usize, self.side as usize, self.large as usize);
        let mut line = vec![[0; 4]; side];
        let mut made = None;
        for y in part.y..part.bottom() {
            let down = (y - top) as usize;
            if made != Some(down / large) {
                made = Some(down / large);
                let from_y = self.at.1 + (down / large) as i32;
                for (across, places) in line.chunks_mut(large).enumerate() {
                    let from = (self.at.0 + across as i32, from_y);
                    let inside = self.from.area().contains(from);
                    let [a, b, c, _] = if inside { self.from.pixel(from.0 as u32, from.1 as u32) } else { [0; 4] };
                    places.fill([a, b, c, 255]);
                }
            }
            let (from, at) = ((part.x - left) as usize, (y as usize * stride + part.x as usize) * 4);
            let under = to.rgba[at..at + part.width as usize * 4].as_chunks_mut::<4>().0;
            for ((under, own), solid) in under.iter_mut().zip(&line[from..]).zip(&self.mask[down * side + from..]) {
                match solid {
                    0 => {}
                    255 => *under = *own,
                    solid => {
                        let share = own.map(|light| (u16::from(light) * u16::from(*solid) / 255) as u8);
                        *under = over(*under, share, *solid);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::blend;

    #[test]
    fn a_sprite_looks_as_its_drawing_on_any_ground_and_stays_in_its_part() {
        let draw = |to: &mut Picture| {
            for x in 0..to.width as i32 {
                blend(to, x, 0, [10, 90, 200, 255], x as f32 / 9.0);
                blend(to, x, 1, [255; 4], 1.0);
                blend(to, x, 1, [0, 60, 30, 255], 0.4);
            }
        };
        let sprite = Sprite::new(10, 3, draw);
        for ground in [[0; 4], [255; 4], [70, 130, 20, 255]] {
            let (mut laid, mut drawn) = (Picture::filled(10, 3, ground), Picture::filled(10, 3, ground));
            sprite.lay(&mut laid, (0, 0), drawn.area());
            draw(&mut drawn);
            let near = laid.rgba.as_chunks::<4>().0.iter().zip(drawn.rgba.as_chunks::<4>().0);
            assert!(near.into_iter().all(|(a, b)| (0..3).all(|at| a[at].abs_diff(b[at]) <= 2)), "{ground:?}");
        }
        let mut large = Picture::filled(20, 20, [9; 4]);
        let part = Area { x: 6, y: 5, width: 3, height: 40 };
        sprite.lay(&mut large, (5, 4), part);
        let changed: Vec<_> = (0..400).filter(|at| large.pixel(at % 20, at / 20) != [9; 4]).collect();
        assert_eq!(changed, [5 * 20 + 6, 5 * 20 + 7, 5 * 20 + 8]);
        // Past the edge is nothing.
        sprite.lay(&mut large, (15, 19), part);
        sprite.lay(&mut large, (-4, -1), Area { x: 0, y: 0, width: 20, height: 20 });
    }

    #[test]
    fn dimming_in_parts_is_dimming_it_all() {
        let mut from = Picture::filled(33, 17, [200, 101, 7, 255]);
        from.rgba[40] = 1;
        let whole = dimmed(&from, 128);
        let mut parts = Picture::filled(33, 17, [0; 4]);
        for x in 0..3 {
            dim(&from, &mut parts, Area { x: x * 11, y: 0, width: 11, height: 17 }, 128);
        }
        assert_eq!(parts, whole);
        assert_eq!(whole.pixel(0, 0), [100, 50, 3, 127]);
    }
}
