//! Layer: what lies over a screenshot: its text, which can be selected as if it were written there, and the boxes around
//! its objects.

// ── Imports ───────────────────────────────
use broshot_core::mirage::{Bounds, Line, Object};
use iro_ui::rune::text::PositionedText;
use iro_ui::rune::{El, Transition, el, positioned_text, row, text};
use iro_ui::style::Look;

use crate::motion;
use crate::theme::{color, face, mark, px};

// ── Private helpers ───────────────────────
/// A share of a letter's height, for how wide one is beside the others. Mirage says where a line is, not each letter.
fn wide(letter: char) -> f32 {
    match letter {
        'i' | 'j' | 'l' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' => 0.28,
        ' ' | 'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '/' | '-' | 'ł' => 0.36,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.88,
        one if one.is_uppercase() => 0.66,
        _ => 0.54,
    }
}

/// The letters of a line and the box of each, the line's width shared between them.
fn letters(line: &Line) -> impl Iterator<Item = (char, [f32; 4])> {
    let [left, top, right, bottom] = line.area;
    let all: f32 = line.text.chars().map(wide).sum();
    let each = (right - left).max(1.0) / all.max(0.01);
    line.text.chars().scan(left, move |at, letter| {
        let (from, width) = (*at, wide(letter) * each);
        *at += width;
        Some((letter, [from, top, width, (bottom - top).max(1.0)]))
    })
}

// ── Public API ────────────────────────────
/// The text of a picture of `size`, to be selected and copied where it is.
pub fn words(lines: &[Line], (width, height): (u32, u32)) -> PositionedText {
    let (mut text, mut boxes) = (String::new(), Vec::new());
    for line in lines {
        for (letter, area) in letters(line) {
            text.push(letter);
            boxes.push(area);
        }
        text.push('\n');
        boxes.push([line.area[2], line.area[1], 0.0, line.area[3] - line.area[1]]);
    }
    PositionedText::new(text, boxes).view_box(width as f32, height as f32)
}

/// The text over its picture; it draws nothing but what's selected.
pub fn over(text: &PositionedText) -> El {
    // Without a color of its own the selection is white, which nobody sees on a page.
    positioned_text(text).w_full().h_full().selection_color(mark().alpha(0.35)).key("picture-text")
}

/// Where a box is on a picture of `size`, for something laid over it.
fn placed(what: El, [left, top, right, bottom]: Bounds, (width, height): (u32, u32)) -> El {
    let (width, height) = (width as f32, height as f32);
    what.pin_frac(
        Some((left / width).clamp(0.0, 1.0)),
        Some((top / height).clamp(0.0, 1.0)),
        Some((1.0 - right / width).clamp(0.0, 1.0)),
        Some((1.0 - bottom / height).clamp(0.0, 1.0)),
    )
    .inert()
}

/// A mark on a line Mirage just read. It comes and goes softly, and never moves.
pub fn marked(look: &Look, line: &Line, size: (u32, u32)) -> El {
    let motion = motion::curve(look, "--iro-dur");
    let mark = el().radius(px(look, "--iro-radius-xs")).fill(mark().alpha(0.2));
    let mark = mark.transition(Transition::opacity()).transition_motion(motion, motion);
    placed(mark, line.area, size).key(format!("mark-{}", key(line)))
}

/// What a line goes by as long as it stays where it is.
pub fn key(line: &Line) -> String {
    let [left, top, ..] = line.area;
    format!("{left:.0}-{top:.0}-{}", line.text)
}

/// A box around an object with its name on it; the one that's `lit` stands out.
pub fn boxed(look: &Look, object: &Object, size: (u32, u32), lit: bool) -> El {
    let (accent, small) = (mark(), px(look, "--iro-radius-xs"));
    let font = face(look, &[("font-size", "var(--iro-text-xs)"), ("font-weight", "600")]);
    let name = text(object.name.as_str()).font(font).color(color(look, "--iro-on-image"));
    let name = row().px(px(look, "--iro-space-1")).radius(small).fill(accent).child(name);
    let edge = el().radius(small).border(if lit { 3.0 } else { 1.5 }, accent);
    let edge = if lit { edge.fill(accent.alpha(0.18)) } else { edge };
    placed(edge.child(name.pin(Some(0.0), Some(0.0), None, None)), object.area, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_has_its_place_in_its_line() {
        let line = Line { text: "Will łódź".into(), area: [10.0, 20.0, 110.0, 40.0], score: 0.9 };
        let boxes: Vec<_> = letters(&line).collect();
        assert_eq!(boxes.len(), 9);
        assert!((boxes[0].1[0] - 10.0).abs() < 0.01);
        let last = boxes[8].1;
        assert!((last[0] + last[2] - 110.0).abs() < 0.01, "the last one ends where the line does");
        assert!(boxes[0].1[2] > boxes[1].1[2], "a W is wider than an i");
        let text = words(&[line.clone(), line], (200, 100));
        assert_eq!(text.text(), "Will łódź\nWill łódź\n");
        assert_eq!(text.char_count(), 20);
    }
}
