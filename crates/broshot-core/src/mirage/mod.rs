//! Mirage: reads a screenshot's text and names what's on it. Mirage sees 512 pixels, so the text is read in overlapping
//! pieces, and what two pieces both saw is put together by its place; the whole picture is looked at once for its
//! objects and scene. The engine itself runs in a program of its own (`helper`).

mod answer;
pub mod helper;

// ── Imports ───────────────────────────────
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Area, Picture};
use answer::Answer;

// ── Constants ─────────────────────────────
/// How much neighbouring pieces share, in pixels: more than a line's height and a long word.
const SHARED: u32 = 130;
/// The longest side of a piece: the best of 320 to 1100 on the test pictures, with `dense_text`
/// (docs/adr/0003-reading-with-mirage.md).
const LONGEST: u32 = 1104;
/// A piece whose colors are all this close to each other has nothing to read.
const FLAT: u8 = 6;
/// How sure Mirage has to be. Under this, lines are noise and objects are guesses.
const TEXT_SURE: f32 = 0.3;
const OBJECT_SURE: f32 = 0.4;
/// How much of the smaller of two boxes the other covers when they're the same line or object.
const SAME: f32 = 0.5;
/// How often a calm reading looks whether somebody waits for it now. A piece full of text takes seconds.
const LOOK: Duration = Duration::from_millis(100);

// ── Types ─────────────────────────────────
/// Left, top, right and bottom, in the picture's pixels.
pub type Bounds = [f32; 4];

/// A line of text, where it is and how sure Mirage is of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    #[serde(rename = "box")]
    pub area: Bounds,
    pub score: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub name: String,
    #[serde(rename = "box")]
    pub area: Bounds,
    pub score: f32,
}

/// Everything Mirage said of a screenshot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reading {
    pub lines: Vec<Line>,
    pub objects: Vec<Object>,
    /// What it takes the picture for: "computer interface, white, screenshot".
    pub scene: String,
    /// One short sentence.
    pub description: String,
}

/// Something that answers as the engine's `cactus_describe` does: the helper, or a test's saved answers.
pub trait Engine {
    /// Looks at `width` by `height` pixels of red, green and blue; the answer is JSON.
    fn describe(&mut self, rgb: &[u8], width: u32, height: u32, options: &str) -> Result<String, String>;
}

/// How a reading goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Stop,
    /// One piece after the other, as nobody waits for it.
    Calmly,
    /// As fast as it can.
    Hurry,
}

// ── Private helpers ───────────────────────
/// Where pieces start along a side, and how long they are.
fn along(side: u32) -> (Vec<u32>, u32) {
    // As few as cover it, all of one length, so the last one doesn't read the same lines again.
    let count = side.saturating_sub(SHARED).div_ceil(LONGEST - SHARED).max(1);
    let long = (side + (count - 1) * SHARED).div_ceil(count);
    ((0..count).map(|i| (side - long) * i / (count - 1).max(1)).collect(), long)
}

fn flat(picture: &Picture, piece: Area) -> bool {
    let (mut least, mut most) = ([255; 3], [0; 3]);
    for pixel in picture.rows(piece).flat_map(|row| row.as_chunks::<4>().0) {
        for channel in 0..3 {
            least[channel] = pixel[channel].min(least[channel]);
            most[channel] = pixel[channel].max(most[channel]);
        }
        if (0..3).any(|channel| most[channel] - least[channel] > FLAT) {
            return false;
        }
    }
    true
}

fn size(area: Bounds) -> f32 {
    (area[2] - area[0]).max(0.0) * (area[3] - area[1]).max(0.0)
}

/// How much of the smaller box the other one covers, 0 to 1.
fn shared(a: Bounds, b: Bounds) -> f32 {
    let both = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    if both[2] <= both[0] || both[3] <= both[1] {
        return 0.0;
    }
    size(both) / size(a).min(size(b)).max(1.0)
}

/// The same line as two pieces saw it, one of them cut off: together they're one, joined where their ends agree.
fn joined(left: &str, right: &str) -> Option<String> {
    let (left, right): (Vec<char>, Vec<char>) = (left.chars().collect(), right.chars().collect());
    let same = |a: &char, b: &char| crate::search::fold(&a.to_string()) == crate::search::fold(&b.to_string());
    // The letters at a cut are often wrong, so up to two on each side may be left out.
    let longest = left.len().min(right.len());
    for long in (4..=longest).rev() {
        for (skip_left, skip_right) in [(0, 0), (1, 0), (0, 1), (1, 1), (2, 0), (0, 2), (2, 1), (1, 2), (2, 2)] {
            if long + skip_left > left.len() || long + skip_right > right.len() {
                continue;
            }
            let end = left.len() - skip_left;
            let from = &left[end - long..end];
            if from.iter().zip(&right[skip_right..skip_right + long]).all(|(a, b)| same(a, b)) {
                return Some(left[..end].iter().chain(&right[skip_right + long..]).collect());
            }
        }
    }
    None
}

/// The lines without those another piece read as well, from top to bottom.
fn merge_lines(mut lines: Vec<Line>) -> Vec<Line> {
    // The longest first: a line that a piece's edge cut off is the shorter one.
    lines.sort_by(|a, b| (b.area[2] - b.area[0]).total_cmp(&(a.area[2] - a.area[0])));
    let mut kept: Vec<Line> = Vec::new();
    for line in lines {
        let height = line.area[3] - line.area[1];
        let level = |other: &Line| {
            let both = line.area[3].min(other.area[3]) - line.area[1].max(other.area[1]);
            both > SAME * height.min(other.area[3] - other.area[1])
        };
        let Some(other) = kept.iter_mut().find(|other| level(other) && shared(line.area, other.area) > 0.0) else {
            kept.push(line);
            continue;
        };
        // One inside the other is the same text again; one that goes on past it is the rest of the line.
        if shared(line.area, other.area) > SAME {
            if line.score > other.score && line.text.chars().count() >= other.text.chars().count() {
                other.text = line.text;
            }
            continue;
        }
        let first = line.area[0] < other.area[0];
        let whole = if first { joined(&line.text, &other.text) } else { joined(&other.text, &line.text) };
        match whole {
            Some(text) => {
                let (a, b) = (line.area, other.area);
                other.area = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
                (other.text, other.score) = (text, other.score.min(line.score));
            }
            None => kept.push(line),
        }
    }
    in_order(&mut kept);
    kept
}

/// The lines that no piece in `left` can change any more. One that reaches into a piece that's still to be read may be cut
/// off there, and would grow or be there twice.
fn settled(mut lines: Vec<Line>, left: &[Area]) -> Vec<Line> {
    lines.retain(|line| {
        let [x, y, right, bottom] = line.area;
        let meets = |piece: &Area| {
            x < piece.right() as f32 && right > piece.x as f32 && y < piece.bottom() as f32 && bottom > piece.y as f32
        };
        !left.iter().any(meets)
    });
    lines
}

/// Sorts lines as they're read: from top to bottom, and those at one height from left to right.
fn in_order(lines: &mut [Line]) {
    lines.sort_by(|a, b| a.area[1].total_cmp(&b.area[1]));
    let mut from = 0;
    for at in 1..=lines.len() {
        let middle = |line: &Line| (line.area[1] + line.area[3]) / 2.0;
        if at < lines.len() && middle(&lines[at]) < lines[from].area[3] && middle(&lines[from]) > lines[at].area[1] {
            continue;
        }
        lines[from..at].sort_by(|a, b| a.area[0].total_cmp(&b.area[0]));
        from = at;
    }
}

/// The objects Mirage is sure of, each once, the surest first.
fn merge_objects(mut objects: Vec<Object>) -> Vec<Object> {
    objects.retain(|object| object.score >= OBJECT_SURE && size(object.area) > 0.0);
    objects.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Object> = Vec::new();
    for object in objects {
        // A small object on a large one of the same name stays: they aren't about the same size.
        let again = |other: &Object| {
            let (a, b) = (size(object.area), size(other.area));
            other.name == object.name && a.min(b) / a.max(b) > SAME && shared(object.area, other.area) > SAME
        };
        if !kept.iter().any(again) {
            kept.push(object);
        }
    }
    kept
}

// ── Public API ────────────────────────────
/// The pieces a picture's text is read in, from top to bottom.
pub fn pieces(width: u32, height: u32) -> Vec<Area> {
    let ((across, wide), (down, high)) = (along(width), along(height));
    let piece = |x, y| Area { x: x as i32, y: y as i32, width: wide, height: high };
    down.iter().flat_map(|y| across.iter().map(|x| piece(*x, *y))).collect()
}

/// Reads all of `picture`: with the first of `engines`, or with all of them side by side while there's a hurry. `go_on` is
/// asked before each piece. `so_far` hears what's known after each piece but the last: the objects and the description, and
/// more and more lines, each as it stays.
pub fn read<E: Engine + Send>(
    picture: &Picture,
    engines: &mut [E],
    mut go_on: impl FnMut() -> Go,
    mut so_far: impl FnMut(&Reading),
) -> Result<Option<Reading>, String> {
    let mut reading = Reading::default();
    if flat(picture, picture.area()) {
        return Ok(Some(reading));
    }
    let whole = json!({ "sections": ["scene", "objects", "reasoning"], "fields": ["bbox", "score"] }).to_string();
    let text = json!({
        "sections": ["text"], "fields": ["bbox", "score"], "dense_text": true, "max_text_lines": 200,
        "max_tokens": 1536,
    });
    let text = text.to_string();
    // The whole picture first, for its objects, then the pieces with something in them.
    let mut areas = pieces(picture.width, picture.height);
    areas.retain(|piece| !flat(picture, *piece));
    areas.insert(0, picture.area());
    let mut found: Vec<Option<Vec<Line>>> = vec![None; areas.len()];
    thread::scope(|threads| {
        let (tell, told) = channel();
        let mut free: Vec<&mut E> = engines.iter_mut().rev().collect();
        let (mut next, mut busy) = (0, 0);
        while found.contains(&None) {
            while next < areas.len() && !free.is_empty() {
                match go_on() {
                    Go::Stop => return Ok(None),
                    Go::Calmly if busy > 0 => break,
                    _ => {}
                }
                let (tell, at, area) = (tell.clone(), next, areas[next]);
                let engine = free.pop().expect("one is free");
                let options = if at == 0 { &whole } else { &text };
                threads.spawn(move || {
                    let look = || engine.describe(&picture.rgb(area), area.width, area.height, options);
                    // A crash is passed on below: without a word from here that would wait forever.
                    let said = catch_unwind(AssertUnwindSafe(look));
                    let _ = tell.send((at, engine, said));
                });
                (next, busy) = (next + 1, busy + 1);
            }
            // While another could help, it looks whether somebody has come to wait.
            let could_help = next < areas.len() && !free.is_empty();
            let heard = if could_help { told.recv_timeout(LOOK).ok() } else { told.recv().ok() };
            let Some((at, engine, said)) = heard else { continue };
            free.push(engine);
            busy -= 1;
            let answer = Answer::read(&said.unwrap_or_else(|crash| resume_unwind(crash))?, areas[at])?;
            if at == 0 {
                reading.objects = merge_objects(answer.objects);
                (reading.scene, reading.description) = (answer.scene, answer.description);
            }
            let lines = if at == 0 { Vec::new() } else { answer.lines };
            found[at] = Some(lines.into_iter().filter(|line| line.score >= TEXT_SURE).collect());
            let left: Vec<Area> = (1..areas.len()).filter(|at| found[*at].is_none()).map(|at| areas[at]).collect();
            reading.lines = settled(merge_lines(found.iter().flatten().flatten().cloned().collect()), &left);
            if found.contains(&None) {
                so_far(&reading);
            }
        }
        Ok(Some(reading))
    })
}

impl Reading {
    /// All of the text, a line for each.
    pub fn text(&self) -> String {
        let lines: Vec<&str> = self.lines.iter().map(|line| line.text.as_str()).collect();
        lines.join("\n")
    }

    /// The names of the objects, each once, with how many there are.
    pub fn named(&self) -> Vec<(&str, usize)> {
        let mut named: Vec<(&str, usize)> = Vec::new();
        for object in &self.objects {
            match named.iter_mut().find(|(name, _)| *name == object.name) {
                Some((_, count)) => *count += 1,
                None => named.push((&object.name, 1)),
            }
        }
        named
    }
}

#[cfg(test)]
mod tests {
    use std::slice::from_mut;
    use std::sync::Barrier;

    use super::*;

    fn line(text: &str, area: Bounds) -> Line {
        Line { text: text.into(), area, score: 0.7 }
    }

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn pieces_cover_the_picture_and_share_their_edges() {
        for (width, height) in [(300, 200), (1920, 1080), (3840, 2160), (1104, 5000), (7680, 1440)] {
            let pieces = pieces(width, height);
            let covered = |x, y| pieces.iter().any(|piece| piece.contains((x, y)));
            for (x, y) in
                (0..width as i32).step_by(97).flat_map(|x| (0..height as i32).step_by(89).map(move |y| (x, y)))
            {
                assert!(covered(x, y), "{width}x{height} at {x}, {y}");
            }
            assert!(pieces.iter().all(|piece| piece.right() <= width as i32 && piece.bottom() <= height as i32));
            let first: Vec<i32> = pieces.iter().filter(|piece| piece.y == 0).map(|piece| piece.x).collect();
            assert!(first.windows(2).all(|two| two[1] - two[0] <= (LONGEST - SHARED) as i32), "{first:?}");
        }
        assert_eq!(pieces(1920, 1080).len(), 2);
    }

    #[test]
    fn a_line_read_twice_is_there_once() {
        let lines = vec![
            line("the export button", [10.0, 100.0, 200.0, 120.0]),
            line("export button", [80.0, 101.0, 200.0, 121.0]),
            line("the next line", [10.0, 125.0, 200.0, 145.0]),
        ];
        assert_eq!(texts(&merge_lines(lines)), ["the export button", "the next line"]);
    }

    #[test]
    fn a_line_cut_in_two_becomes_one() {
        let lines = vec![
            line("Prosze o przeslanie faktury nr 2026/12/0417 na kwotq", [70.0, 100.0, 960.0, 130.0]),
            line("tury nr 2026/12/0417 na kwote do konca tygodnia.", [830.0, 101.0, 1500.0, 131.0]),
        ];
        let merged = merge_lines(lines);
        assert_eq!(texts(&merged), ["Prosze o przeslanie faktury nr 2026/12/0417 na kwote do konca tygodnia."]);
        assert_eq!(merged[0].area, [70.0, 100.0, 1500.0, 131.0]);
    }

    #[test]
    fn lines_beside_each_other_stay_apart_and_in_order() {
        let lines = vec![
            line("Size", [300.0, 9.0, 340.0, 29.0]),
            line("below", [10.0, 40.0, 60.0, 60.0]),
            line("Name", [10.0, 12.0, 60.0, 32.0]),
        ];
        assert_eq!(texts(&merge_lines(lines)), ["Name", "Size", "below"]);
    }

    #[test]
    fn repeated_objects_are_one_and_guesses_go() {
        let object = |name: &str, area, score| Object { name: name.into(), area, score };
        let objects = vec![
            object("cat", [0.0, 0.0, 100.0, 100.0], 0.6),
            object("cat", [5.0, 5.0, 104.0, 98.0], 0.8),
            object("cat", [10.0, 10.0, 30.0, 30.0], 0.5),
            object("dog", [0.0, 0.0, 100.0, 100.0], 0.55),
            object("bird", [200.0, 0.0, 300.0, 100.0], 0.2),
        ];
        let merged = merge_objects(objects);
        let names: Vec<_> = merged.iter().map(|object| (object.name.as_str(), object.score)).collect();
        assert_eq!(names, [("cat", 0.8), ("dog", 0.55), ("cat", 0.5)]);
    }

    /// Answers from a list, and notes the size of what it was asked about.
    struct Saved(Vec<&'static str>, Vec<(u32, u32)>);

    impl Engine for Saved {
        fn describe(&mut self, rgb: &[u8], width: u32, height: u32, _: &str) -> Result<String, String> {
            assert_eq!(rgb.len(), (width * height * 3) as usize);
            self.1.push((width, height));
            Ok(self.0.remove(0).into())
        }
    }

    fn half_empty() -> Picture {
        // Nothing but white past 700 pixels, so the last piece has nothing to read.
        let mut picture = Picture::filled(2700, 200, [255; 4]);
        picture.rgba[400] = 0;
        picture
    }

    #[test]
    fn saved_answers_become_a_reading() {
        let mut engine = Saved(
            vec![
                r#"{"scene":{"background":"white","style":"document"},
                    "objects":[{"name":"cat","bbox":[0,0,500,500],"score":0.7}],
                    "reasoning":"lang: en | white document with a cat | cats are animals"}"#,
                r#"{"text":[{"string":"Hello","bbox":[0,100,500,300],"score":0.8},
                    {"string":"~","bbox":[0,400,50,500],"score":0.1}]}"#,
            ],
            Vec::new(),
        );
        let mut heard = Vec::new();
        let reading = read(&half_empty(), from_mut(&mut engine), || Go::Calmly, |so_far| heard.push(so_far.clone()))
            .unwrap()
            .unwrap();
        assert_eq!(heard, [Reading { lines: Vec::new(), ..reading.clone() }], "the objects come before the text");
        assert_eq!(engine.1, [(2700, 200), (987, 200)], "the empty pieces are skipped");
        assert_eq!(
            (reading.text().as_str(), reading.lines[0].area.map(f32::round)),
            ("Hello", [0.0, 20.0, 494.0, 60.0])
        );
        assert_eq!(reading.objects[0].area, [0.0, 0.0, 1350.0, 100.0]);
        assert_eq!(
            (reading.scene.as_str(), reading.description.as_str()),
            ("white, document", "White document with a cat")
        );
    }

    /// Reads made-up lines as each piece sees them, cut off at its edges.
    struct Cut {
        lines: Vec<Line>,
        left: Vec<Area>,
    }

    /// A letter's width in `Cut`.
    const LETTER: f32 = 10.0;

    impl Engine for Cut {
        fn describe(&mut self, _: &[u8], _: u32, _: u32, options: &str) -> Result<String, String> {
            if !options.contains("dense_text") {
                return Ok("{}".into());
            }
            let piece = self.left.remove(0);
            let (from, to) = (piece.x as f32, piece.right() as f32);
            let seen = self.lines.iter().filter_map(|line| {
                let [x, y, _, bottom] = line.area;
                let inside = |at: usize| {
                    let left = x + at as f32 * LETTER;
                    left >= from && left + LETTER <= to
                };
                let kept: Vec<(usize, char)> = line.text.chars().enumerate().filter(|(at, _)| inside(*at)).collect();
                let (first, last) = (kept.first()?.0 as f32, kept.last()?.0 as f32);
                let down = |y: f32| (y - piece.y as f32) / piece.height as f32 * 1000.0;
                let across = |x: f32| (x - from) / piece.width as f32 * 1000.0;
                let (top, bottom) = (down(y), down(bottom));
                (top >= 0.0 && bottom <= 1000.0).then(|| {
                    let bounds = [across(x + first * LETTER), top, across(x + (last + 1.0) * LETTER), bottom];
                    let text: String = kept.iter().map(|(_, letter)| letter).collect();
                    json!({ "string": text, "bbox": bounds, "score": 0.9 })
                })
            });
            Ok(json!({ "text": seen.collect::<Vec<_>>() }).to_string())
        }
    }

    #[test]
    fn what_is_shown_while_it_reads_stays_as_it_is() {
        let (width, height) = (2900, 2000);
        let mut picture = Picture::filled(width, height, [255; 4]);
        // Something in every piece.
        for piece in pieces(width, height) {
            let at = ((piece.y as u32 + 300) * width + piece.x as u32 + 300) as usize * 4;
            picture.rgba[at] = 0;
        }
        // Short ones beside each other, and some over two pieces and all three.
        let text = "It was the seventeenth harbor lantern that nobody had counted, so Maya wrote it down again";
        let mut lines = Vec::new();
        for row in 0..60 {
            let y = 20.0 + row as f32 * 32.0;
            let long = [text.len(), 24, 3 * text.len()][row % 3];
            let words: String = format!("{row} {}", [text; 3].join(" ")).chars().take(long).collect();
            for x in (0..if row % 3 == 1 { 7 } else { 1 }).map(|n| 30.0 + n as f32 * 400.0) {
                let words = words.trim();
                lines.push(line(words, [x, y, x + words.len() as f32 * LETTER, y + 20.0]));
            }
        }
        let count = lines.len();
        let mut engine = Cut { lines, left: pieces(width, height) };
        let mut heard: Vec<Reading> = Vec::new();
        let whole =
            read(&picture, from_mut(&mut engine), || Go::Calmly, |so_far| heard.push(so_far.clone())).unwrap().unwrap();
        assert_eq!(heard.len(), pieces(width, height).len(), "after the objects and after each piece but the last");
        assert_eq!(whole.lines.len(), count);
        assert!(heard[1].lines.len() > 10, "the first piece's own lines show at once");
        heard.push(whole);
        for two in heard.windows(2) {
            let gone: Vec<_> = two[0].lines.iter().filter(|line| !two[1].lines.contains(line)).collect();
            assert!(gone.is_empty(), "shown, then changed: {gone:?}");
        }
    }

    /// Says the number that a piece begins with, once as many look at one as `meet` says.
    struct Numbers<'a> {
        meet: Option<&'a Barrier>,
        asked: usize,
    }

    impl Engine for Numbers<'_> {
        fn describe(&mut self, rgb: &[u8], _: u32, _: u32, options: &str) -> Result<String, String> {
            self.asked += 1;
            self.meet.map(Barrier::wait);
            let text = if options.contains("dense_text") {
                json!([{ "string": format!("piece {}", rgb[0]), "bbox": [200, 200, 600, 300], "score": 0.9 }])
            } else {
                json!([])
            };
            Ok(json!({ "text": text, "reasoning": "lang: en | three numbers | a test" }).to_string())
        }
    }

    #[test]
    fn two_read_side_by_side_only_in_a_hurry_and_find_the_same() {
        let mut picture = Picture::filled(2700, 200, [255; 4]);
        let pieces = pieces(2700, 200);
        for (at, piece) in pieces.iter().enumerate() {
            picture.rgba[piece.x as usize * 4] = at as u8;
        }
        assert_eq!(pieces.len(), 3, "with the look at all of it that's twice for each of two");
        let (meet, mut texts) = (Barrier::new(2), Vec::new());
        for (go, meet, asked) in [(Go::Hurry, Some(&meet), [2, 2]), (Go::Calmly, None, [4, 0])] {
            let mut engines = [0, 1].map(|_| Numbers { meet, asked: 0 });
            let reading = read(&picture, &mut engines, || go, |_| {}).unwrap().unwrap();
            assert_eq!(engines.iter().map(|one| one.asked).collect::<Vec<_>>(), asked, "{go:?}");
            texts.push(reading);
        }
        assert_eq!(texts[0].text(), "piece 0\npiece 1\npiece 2");
        assert_eq!(texts[0], texts[1]);
    }

    #[test]
    fn an_empty_picture_asks_nothing_and_a_stop_is_heard() {
        let mut engine = Saved(Vec::new(), Vec::new());
        assert_eq!(
            read(&Picture::filled(900, 900, [3; 4]), from_mut(&mut engine), || Go::Calmly, |_| {}),
            Ok(Some(Reading::default()))
        );
        assert_eq!(read(&half_empty(), from_mut(&mut engine), || Go::Stop, |_| {}), Ok(None));
        assert!(engine.1.is_empty());
    }
}
