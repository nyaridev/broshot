//! Text: draws words into pixels, for the editor's text and for the labels of the selection screen, which has no window
//! toolkit under it. The app hands in its own fonts.

// ── Imports ───────────────────────────────
use ab_glyph::{Font, FontArc, FontVec, GlyphId, PxScale, ScaleFont, VariableFont};

use crate::Picture;

// ── Types ─────────────────────────────────
/// The fonts words are drawn with: each letter in the first that has it.
#[derive(Clone)]
pub struct Fonts(Vec<FontArc>);

/// Words laid out on one line or several, ready to be drawn.
struct Laid {
    glyphs: Vec<(usize, GlyphId, f32, f32)>,
    width: f32,
    height: f32,
}

// ── Public API ────────────────────────────
impl Fonts {
    /// From font files; those that can't be read are left out. `weight` is for variable ones, 400 is regular.
    pub fn new(files: impl IntoIterator<Item = Vec<u8>>, weight: f32) -> Fonts {
        let read = files.into_iter().filter_map(|file| {
            let mut font = FontVec::try_from_vec(file).ok()?;
            font.set_variation(b"wght", weight);
            Some(FontArc::new(font))
        });
        Fonts(read.collect())
    }

    fn lay(&self, words: &str, size: f32) -> Laid {
        let line_height = (size * 1.3).round();
        let (mut glyphs, mut width, mut lines) = (Vec::new(), 0.0_f32, 0.0);
        for line in words.split('\n') {
            let (mut x, mut before): (f32, Option<(usize, GlyphId)>) = (0.0, None);
            // All letters of a line stand on the first font's baseline.
            let base = self.0.first().map_or(size, |font| font.as_scaled(self.scale(font, size)).ascent());
            for letter in line.chars().filter(|letter| !letter.is_control()) {
                let having = self.0.iter().position(|font| font.glyph_id(letter).0 != 0).unwrap_or(0);
                let Some(font) = self.0.get(having) else { continue };
                let (font_at, id) = (font.as_scaled(self.scale(font, size)), font.glyph_id(letter));
                if let Some((_, other)) = before.filter(|(other, _)| *other == having) {
                    x += font_at.kern(other, id);
                }
                glyphs.push((having, id, x, lines * line_height + base));
                x += font_at.h_advance(id);
                before = Some((having, id));
            }
            width = width.max(x);
            lines += 1.0;
        }
        Laid { glyphs, width, height: lines * line_height }
    }

    /// The scale at which a font's letters are `size` pixels to the em, as other programs count it.
    fn scale(&self, font: &FontArc, size: f32) -> PxScale {
        let em = font.units_per_em().unwrap_or(1000.0);
        PxScale::from(size * font.height_unscaled() / em)
    }

    /// How much room `words` take at `size`, in pixels.
    pub fn measure(&self, words: &str, size: f32) -> (f32, f32) {
        let laid = self.lay(words, size);
        (laid.width, laid.height)
    }

    /// Draws `words` with their top left at `at`.
    pub fn draw(&self, picture: &mut Picture, words: &str, at: (f32, f32), size: f32, color: [u8; 4]) {
        for (font, id, x, y) in self.lay(words, size).glyphs {
            let font = &self.0[font];
            let glyph = id.with_scale_and_position(self.scale(font, size), ab_glyph::point(at.0 + x, at.1 + y));
            let Some(drawn) = font.outline_glyph(glyph) else { continue };
            let from = drawn.px_bounds().min;
            drawn.draw(|dx, dy, share| {
                blend(picture, from.x as i32 + dx as i32, from.y as i32 + dy as i32, color, share);
            });
        }
    }
}

/// Puts `color` over a pixel, `share` of it from 0 to 1; outside the picture nothing happens.
pub fn blend(picture: &mut Picture, x: i32, y: i32, color: [u8; 4], share: f32) {
    if x < 0 || y < 0 || x >= picture.width as i32 || y >= picture.height as i32 {
        return;
    }
    let at = (y as usize * picture.width as usize + x as usize) * 4;
    let share = share.clamp(0.0, 1.0) * f32::from(color[3]) / 255.0;
    for channel in 0..3 {
        let under = f32::from(picture.rgba[at + channel]);
        picture.rgba[at + channel] = (under + (f32::from(color[channel]) - under) * share).round() as u8;
    }
}
