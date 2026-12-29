//! Picture: a screenshot's pixels, and the file formats it's written in and read from.

// ── Imports ───────────────────────────────
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, ImageReader, imageops};
use serde::{Deserialize, Serialize};

// ── Types ─────────────────────────────────
/// Red, green, blue and an alpha of 255 for each pixel, row by row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A part of a picture or of the desktop, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Png,
    Jpg,
    Webp,
}

// ── Public API ────────────────────────────
impl Format {
    pub const ALL: [Format; 3] = [Format::Png, Format::Jpg, Format::Webp];

    pub fn name(self) -> &'static str {
        match self {
            Format::Png => "PNG",
            Format::Jpg => "JPG",
            Format::Webp => "WebP",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpg => "jpg",
            Format::Webp => "webp",
        }
    }

    /// The format of a file by its name; none for one that isn't a screenshot.
    pub fn of(path: &Path) -> Option<Format> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" => Some(Format::Png),
            "jpg" | "jpeg" => Some(Format::Jpg),
            "webp" => Some(Format::Webp),
            _ => None,
        }
    }

    /// Whether a smaller file costs some of the picture. PNG keeps every pixel.
    pub fn has_quality(self) -> bool {
        self != Format::Png
    }
}

impl Area {
    pub fn right(self) -> i32 {
        self.x.saturating_add_unsigned(self.width)
    }

    pub fn bottom(self) -> i32 {
        self.y.saturating_add_unsigned(self.height)
    }

    /// The area between two corners, whichever way it was drawn, both of them in it.
    pub fn between(a: (i32, i32), b: (i32, i32)) -> Area {
        let (x, y) = (a.0.min(b.0), a.1.min(b.1));
        Area { x, y, width: a.0.abs_diff(b.0) + 1, height: a.1.abs_diff(b.1) + 1 }
    }

    /// What both have; none when that's nothing.
    pub fn within(self, other: Area) -> Option<Area> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (right, bottom) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        (right > x && bottom > y).then(|| Area { x, y, width: right.abs_diff(x), height: bottom.abs_diff(y) })
    }

    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
}

impl Picture {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Picture {
        assert_eq!(rgba.len(), width as usize * height as usize * 4, "a picture's pixels fill it");
        Picture { width, height, rgba }
    }

    /// One color all over.
    pub fn filled(width: u32, height: u32, color: [u8; 4]) -> Picture {
        Picture { width, height, rgba: color.repeat(width as usize * height as usize) }
    }

    pub fn area(&self) -> Area {
        Area { x: 0, y: 0, width: self.width, height: self.height }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba[at..at + 4].try_into().expect("four bytes")
    }

    /// The rows of `area`, which lies in the picture.
    pub fn rows(&self, area: Area) -> impl Iterator<Item = &[u8]> {
        let (stride, from, long) = (self.width as usize * 4, area.x as usize * 4, area.width as usize * 4);
        (area.y as usize..area.bottom() as usize).map(move |y| &self.rgba[y * stride + from..][..long])
    }

    /// The part of the picture in `area`; none when that's outside it.
    pub fn crop(&self, area: Area) -> Option<Picture> {
        let area = area.within(self.area())?;
        // Row by row: byte by byte takes 40 ms longer on a full screen.
        let mut rgba = Vec::with_capacity(area.width as usize * area.height as usize * 4);
        self.rows(area).for_each(|row| rgba.extend_from_slice(row));
        Some(Picture { width: area.width, height: area.height, rgba })
    }

    /// Puts `part` of `from` on this one with its top left at `x` and `y`. What has no room or isn't there is left out.
    pub fn paste(&mut self, from: &Picture, part: Area, (x, y): (i32, i32)) {
        let (right, down) = (x - part.x, y - part.y);
        let moved = |area: Area, by: i32| Area { x: area.x + right * by, y: area.y + down * by, ..area };
        let there = part.within(from.area()).and_then(|part| moved(part, 1).within(self.area()));
        let Some(there) = there else { return };
        let (stride, left, long) = (self.width as usize * 4, there.x as usize * 4, there.width as usize * 4);
        for (y, row) in (there.y as usize..).zip(from.rows(moved(there, -1))) {
            self.rgba[y * stride + left..][..long].copy_from_slice(row);
        }
    }

    /// Red, green and blue of `area` alone, as encoders and Mirage take them.
    pub fn rgb(&self, area: Area) -> Vec<u8> {
        let mut rgb = Vec::with_capacity(area.width as usize * area.height as usize * 3);
        for row in self.rows(area) {
            row.as_chunks::<4>().0.iter().for_each(|pixel| rgb.extend_from_slice(&pixel[..3]));
        }
        rgb
    }

    /// The whole picture made smaller to fit in `width` by `height`; one that fits already stays as it is.
    pub fn fitted(&self, width: u32, height: u32) -> Picture {
        let share = (f64::from(width) / f64::from(self.width)).min(f64::from(height) / f64::from(self.height));
        if share >= 1.0 || self.rgba.is_empty() {
            return self.clone();
        }
        let sides = [self.width, self.height].map(|side| ((f64::from(side) * share).round() as u32).max(1));
        let whole = image::ImageBuffer::<image::Rgba<u8>, &[u8]>::from_raw(self.width, self.height, &self.rgba[..])
            .expect("a picture's pixels fill it");
        // Averages what a pixel covers, so small text stays gray and doesn't break up.
        let small = imageops::thumbnail(&whole, sides[0], sides[1]);
        Picture { width: sides[0], height: sides[1], rgba: small.into_raw() }
    }

    /// The picture as a file's bytes; `quality` goes from 1 to 100 and only counts where there is one.
    pub fn encode(&self, format: Format, quality: u8) -> Result<Vec<u8>, String> {
        let quality = quality.clamp(1, 100);
        let mut bytes = Vec::new();
        let (w, h) = (self.width, self.height);
        match format {
            // One filter for all rows: trying each for every row takes twice as long, and the file is 3 to 10 % smaller.
            Format::Png => PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::Paeth)
                .write_image(&self.rgb(self.area()), w, h, ExtendedColorType::Rgb8)
                .map_err(|error| error.to_string())?,
            Format::Jpg => JpegEncoder::new_with_quality(&mut bytes, quality)
                .write_image(&self.rgb(self.area()), w, h, ExtendedColorType::Rgb8)
                .map_err(|error| error.to_string())?,
            Format::Webp => {
                let rgb = self.rgb(self.area());
                let made = webp::Encoder::from_rgb(&rgb, w, h).encode_simple(false, f32::from(quality));
                bytes = made.map_err(|error| format!("WebP can't hold this picture: {error:?}"))?.to_vec();
            }
        }
        Ok(bytes)
    }

    /// Reads a picture file; see-through parts become white, as a screenshot has none.
    pub fn read(path: &Path) -> Result<Picture, String> {
        let reader = ImageReader::open(path).and_then(ImageReader::with_guessed_format);
        let image = reader.map_err(|error| error.to_string())?.decode().map_err(|error| error.to_string())?;
        let mut image = image.into_rgba8();
        for pixel in image.pixels_mut().filter(|pixel| pixel[3] < 255) {
            let alpha = u32::from(pixel[3]);
            for channel in 0..3 {
                pixel[channel] = ((u32::from(pixel[channel]) * alpha + 255 * (255 - alpha)) / 255) as u8;
            }
            pixel[3] = 255;
        }
        Ok(Picture { width: image.width(), height: image.height(), rgba: image.into_raw() })
    }

    /// A picture file's width and height, from its first bytes.
    pub fn size_of(path: &Path) -> Option<(u32, u32)> {
        ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_pasted_as_far_as_there_is_room() {
        let from = gradient(20, 10);
        let mut to = Picture::filled(8, 8, [1; 4]);
        to.paste(&from, Area { x: 16, y: 2, width: 10, height: 4 }, (6, -1));
        assert_eq!((to.pixel(6, 0), to.pixel(7, 2)), (from.pixel(16, 3), from.pixel(17, 5)));
        assert_eq!((to.pixel(5, 0), to.pixel(6, 3)), ([1; 4], [1; 4]));
        to.paste(&from, Area { x: 30, y: 0, width: 5, height: 5 }, (0, 0));
        assert_eq!(to.pixel(0, 0), [1; 4]);
    }

    fn gradient(width: u32, height: u32) -> Picture {
        let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        Picture::new(width, height, pixels.flat_map(|(x, y)| [x as u8, y as u8, 90, 255]).collect())
    }

    #[test]
    fn every_format_comes_back_as_it_was() {
        let folder = tempfile::tempdir().unwrap();
        let picture = gradient(64, 48);
        for format in Format::ALL {
            let path = folder.path().join("shot").with_extension(format.extension());
            std::fs::write(&path, picture.encode(format, 95).unwrap()).unwrap();
            let read = Picture::read(&path).unwrap();
            assert_eq!(Picture::size_of(&path), Some((64, 48)));
            let off = picture.rgba.iter().zip(&read.rgba).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(off <= if format.has_quality() { 24 } else { 0 }, "{}: {off}", format.name());
        }
    }

    #[test]
    fn a_lower_quality_makes_a_smaller_file() {
        let picture = gradient(200, 200);
        for format in [Format::Jpg, Format::Webp] {
            assert!(picture.encode(format, 20).unwrap().len() < picture.encode(format, 95).unwrap().len());
        }
    }

    #[test]
    fn a_crop_keeps_to_the_picture() {
        let picture = gradient(10, 10);
        let part = picture.crop(Area { x: 8, y: -2, width: 9, height: 4 }).unwrap();
        assert_eq!((part.width, part.height, part.pixel(0, 1)), (2, 2, [8, 1, 90, 255]));
        assert!(picture.crop(Area { x: 10, y: 0, width: 5, height: 5 }).is_none());
    }

    #[test]
    fn an_area_holds_both_its_corners() {
        let area = Area { x: -3, y: 2, width: 4, height: 1 };
        assert_eq!(Area::between((0, 2), (-3, 2)), area);
        assert_eq!((area.right(), area.contains((0, 2)), area.contains((1, 2))), (1, true, false));
    }

    #[test]
    fn a_smaller_copy_keeps_its_shape() {
        let small = gradient(200, 100).fitted(50, 50);
        assert_eq!((small.width, small.height), (50, 25));
        assert_eq!(gradient(20, 10).fitted(50, 50).width, 20, "it's never enlarged");
    }
}
