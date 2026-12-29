//! Editor: draws on a screenshot: arrows, shapes, lines by hand, text and blurs, and cuts it. The marks stay movable until it's saved, as a
//! copy or over the original. What's shown is the picture as it will be saved, drawn smaller by the same code.

mod view;

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::sync::Arc;

use broshot_core::catalog::Catalog;
use broshot_core::edit::{History, Mark, Marks, Point};
use broshot_core::shapes::Shape;
use broshot_core::{Area, Picture, library as shelf, names, save};
use chrono::{DateTime, Local};
use iro_ui::CropBoxState;
use iro_ui::rune::{Drag, Key, KeyEvent, Phase, Pixels, TextEdit, Tx};

use crate::app::{App, fonts};
use crate::parts::swatches::COLORS;
use crate::shots::Shot;
use crate::wake::Wake;
use crate::{clipboard, library, shots, viewer};

pub use view::view;

// ── Constants ─────────────────────────────
/// The largest picture that's drawn on while editing; the whole one is drawn once, when it's saved.
const PREVIEW: (u32, u32) = (1920, 1200);
/// How thick a line is on a picture 1000 pixels wide, and how large text is.
pub const SIZES: [(&str, f32); 3] = [("Small", 3.0), ("Medium", 5.0), ("Large", 9.0)];
const TEXT: f32 = 6.0;
/// How much of a see-through mark covers the picture, of 255.
const CLEAR: u8 = 90;
/// A drag shorter than this, in points, is only a press.
const PRESS: f32 = 4.0;
/// How far apart the points of a line drawn by hand are at least, in points of the window.
const STEP: f32 = 2.0;
/// The text field, which gets the keyboard as a text is placed.
pub const TYPING: &str = "mark-text";

// ── Types ─────────────────────────────────
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    /// Picks marks and moves them.
    Move,
    Crop,
    #[default]
    Arrow,
    Shape,
    /// Draws a line by hand.
    Draw,
    Text,
    Blur,
}

/// A text being typed, already drawn where it will be.
struct Typing {
    at: Point,
    words: TextEdit,
}

pub struct State {
    shot: Option<Shot>,
    /// Its file; none for one that was never saved.
    path: Option<PathBuf>,
    /// The original as large as it's drawn on, and how large that is beside it.
    base: Arc<Picture>,
    share: f32,
    shown: Pixels,
    /// What `shown` has drawn.
    drawn: Option<Marks>,
    history: History,
    /// The marks as they were last saved.
    saved: Marks,
    tool: Tool,
    color: usize,
    size: usize,
    shape: Shape,
    filled: bool,
    /// What's drawn shows the picture through it.
    clear: bool,
    /// Where the pointer was in the line that's being drawn by hand.
    trail: Vec<Point>,
    /// The mark under the pointer while it's drawn.
    draft: Option<Mark>,
    /// The mark that's picked, and what it was when a drag took it.
    picked: Option<usize>,
    held: Option<Mark>,
    typing: Option<Typing>,
    crop: CropBoxState,
    /// The last step was a crop, which the next one only corrects.
    cropping: bool,
    /// It's on its way to the disk, and can't be changed until that's done.
    pub saving: bool,
    /// Why it can't be opened.
    error: Option<String>,
    /// Whether to leave without saving is being asked.
    pub leaving: bool,
    /// The text field is new and wants the keyboard.
    focus: bool,
}

// ── Private helpers ───────────────────────
impl State {
    fn new(shot: Option<Shot>, path: Option<PathBuf>) -> State {
        let mut state = State {
            shot: None,
            path,
            base: Arc::default(),
            share: 1.0,
            shown: Pixels::new(),
            drawn: None,
            history: History::default(),
            saved: Marks::default(),
            tool: Tool::default(),
            color: 0,
            size: 1,
            shape: Shape::default(),
            filled: false,
            clear: false,
            trail: Vec::new(),
            draft: None,
            picked: None,
            held: None,
            typing: None,
            crop: CropBoxState::default(),
            cropping: false,
            saving: false,
            error: None,
            leaving: false,
            focus: false,
        };
        if let Some(shot) = shot {
            state.put(shot);
        }
        state
    }

    fn put(&mut self, shot: Shot) {
        let base = shot.picture.fitted(PREVIEW.0, PREVIEW.1);
        self.share = base.width as f32 / shot.picture.width.max(1) as f32;
        (self.base, self.shot, self.drawn) = (Arc::new(base), Some(shot), None);
    }

    fn original(&self) -> &Picture {
        self.shot.as_ref().map_or(&self.base, |shot| &shot.picture)
    }

    /// How thick a line is on this picture: one of 4000 pixels needs a thicker one than one of 400.
    fn width(&self) -> f32 {
        let side = self.original().width.max(self.original().height) as f32;
        (SIZES[self.size].1 * (side / 1000.0).clamp(0.6, 4.0)).round().max(2.0)
    }

    fn typed(&self) -> Option<Mark> {
        let typing = self.typing.as_ref()?;
        let (color, size) = (COLORS[self.color].1, (self.width() * TEXT).round());
        Some(Mark::Text { at: typing.at, words: typing.words.text.clone(), color, size })
    }

    /// What the picture shows now: the marks with the one that's being drawn or typed.
    fn showing(&self) -> Marks {
        let mut marks = self.history.now.clone();
        marks.marks.extend(self.draft.clone().or_else(|| self.typed()));
        marks
    }

    /// The mark between two points for the tool that's picked.
    fn mark(&self, from: Point, to: Point) -> Option<Mark> {
        let [r, g, b, solid] = COLORS[self.color].1;
        let (color, width) = ([r, g, b, if self.clear { CLEAR } else { solid }], self.width());
        match self.tool {
            Tool::Arrow => Some(Mark::Arrow { from, to, color, width }),
            Tool::Shape => {
                let (shape, filled) = (self.shape, self.filled && self.shape.closed());
                Some(Mark::Shape { shape, from, to, color, width, filled })
            }
            Tool::Draw => Some(Mark::Pen { points: self.trail.clone(), color, width }),
            Tool::Blur => Some(Mark::Blur { from, to }),
            Tool::Move | Tool::Crop | Tool::Text => None,
        }
    }

    /// The typed text becomes a mark; an empty one is dropped.
    fn end_typing(&mut self) {
        let mark = self.typed();
        self.typing = None;
        if let Some(mark @ Mark::Text { .. }) = mark
            && matches!(&mark, Mark::Text { words, .. } if !words.trim().is_empty())
        {
            self.history.change(|now| now.marks.push(mark));
        }
    }

    fn pick(&mut self, tool: Tool) {
        self.end_typing();
        (self.tool, self.picked, self.cropping) = (tool, None, false);
    }

    /// Takes the picked mark away.
    fn remove(&mut self) {
        if let Some(at) = self.picked.take() {
            self.history.change(|now| _ = (at < now.marks.len()).then(|| now.marks.remove(at)));
        }
    }

    fn undo(&mut self) {
        (self.picked, self.cropping) = (None, false);
        if self.typing.take().is_none() {
            self.history.undo();
        }
    }

    fn redo(&mut self) {
        (self.picked, self.typing, self.cropping) = (None, None, false);
        self.history.redo();
    }

    /// Something was drawn that's in no file, nor on its way to one.
    pub fn unsaved(&self) -> bool {
        let typed = self.typing.as_ref().is_some_and(|typing| !typing.words.text.is_empty());
        !self.saving && (self.history.now != self.saved || typed)
    }

    /// The pointer on the picture, in the original's pixels: `d` is a drag over all of it. `even` makes a shape as wide as
    /// it's high.
    fn drag(&mut self, d: &Drag, even: bool) {
        let (width, height) = (self.original().width as f32, self.original().height as f32);
        let point = |x: f32, y: f32| (x / d.w.max(1.0) * width, y / d.h.max(1.0) * height);
        let (from, mut to) = (point(d.start_x, d.start_y), point(d.x, d.y));
        if even && self.tool == Tool::Shape && self.shape.closed() {
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            let side = dx.abs().max(dy.abs());
            to = (from.0 + side.copysign(dx), from.1 + side.copysign(dy));
        }
        let mut far = d.dx.hypot(d.dy) >= PRESS;
        if self.tool == Tool::Draw {
            if d.phase == Phase::Down {
                self.trail = vec![from];
            }
            let step = STEP * width / d.w.max(1.0);
            if self.trail.last().is_some_and(|last| (to.0 - last.0).hypot(to.1 - last.1) >= step) {
                self.trail.push(to);
            }
            // It may end where it began.
            far = self.trail.len() > 1;
        }
        if d.cancelled {
            (self.draft, self.held) = (None, None);
            return;
        }
        match (self.tool, d.phase) {
            (Tool::Crop, _) => {}
            (Tool::Text, Phase::Up) => {
                self.end_typing();
                self.typing = Some(Typing { at: from, words: TextEdit::new("") });
                self.focus = true;
            }
            (Tool::Text, _) => {}
            (Tool::Move, Phase::Down) => {
                let reach = 8.0 * width / d.w.max(1.0);
                // The one on top is meant.
                self.picked = self.history.now.marks.iter().rposition(|mark| mark.hit(from, fonts(), reach));
                self.held = self.picked.map(|at| self.history.now.marks[at].clone());
            }
            (Tool::Move, phase) => {
                let (Some(at), Some(held)) = (self.picked, &self.held) else { return };
                let moved = held.moved((to.0 - from.0, to.1 - from.1));
                if phase == Phase::Move {
                    // Shown in its place, and one step back once it's let go of.
                    if far && let Some(mark) = self.history.now.marks.get_mut(at) {
                        *mark = moved;
                    }
                } else {
                    let held = self.held.take().expect("held since the press");
                    self.history.now.marks[at] = held;
                    if far {
                        self.history.change(|now| now.marks[at] = moved);
                    }
                }
            }
            (_, Phase::Up) => {
                self.draft = None;
                if let Some(mark) = self.mark(from, to).filter(|_| far) {
                    self.history.change(|now| now.marks.push(mark));
                }
            }
            _ => self.draft = self.mark(from, to).filter(|_| far),
        }
    }

    fn crop_to(&mut self, area: Area) {
        let whole = self.original().area();
        let crop = area.within(whole).filter(|area| *area != whole);
        // The box says each point it's dragged over, which is one step to undo.
        if self.cropping {
            self.history.now.crop = crop;
        } else {
            self.cropping = self.history.now.crop != crop;
            self.history.change(|now| now.crop = crop);
        }
    }
}

/// Does something with the editor, unless its picture is being saved.
fn with(s: &mut App, act: impl FnOnce(&mut State)) {
    if let Some(editor) = s.editor.as_mut().filter(|editor| !editor.saving) {
        act(editor);
    }
}

/// Whether another picture may take the editor's place.
fn is_free(s: &App) -> bool {
    s.editor.as_ref().is_none_or(|editor| !editor.unsaved() && !editor.saving)
}

/// What's known of a file that's opened by its path.
fn read(dir: &std::path::Path, path: &std::path::Path) -> Result<Shot, String> {
    let picture = Picture::read(path)?;
    let entry = Catalog::open(dir).and_then(|catalog| catalog.entry(path)).ok().flatten();
    let note = save::note(path).unwrap_or_default();
    let taken = entry.and_then(|entry| DateTime::from_timestamp(entry.taken, 0));
    let taken = taken.map_or_else(Local::now, |at| at.with_timezone(&Local));
    let (width, height) = (picture.width, picture.height);
    Ok(Shot {
        picture: Arc::new(picture),
        about: names::Shot { taken, app: note.app, title: note.title, width, height },
    })
}

/// Saves the picture with its marks: over the original, or beside it. One without a file is saved like a new screenshot.
fn save(s: &mut App, replace: bool, tx: &mut Tx) {
    let quality = s.settings.picked().quality;
    let (reads, rules) = (s.settings.mirage.on, s.settings.mirage.rules.clone());
    let Some(editor) = s.editor.as_mut().filter(|editor| !editor.saving) else { return };
    editor.end_typing();
    let Some(shot) = editor.shot.clone() else { return };
    let marks = editor.history.now.clone();
    editor.saved = marks.clone();
    let Some(original) = editor.path.clone() else {
        let picture = Arc::new(marks.finish(&shot.picture, fonts()));
        let about = names::Shot { width: picture.width, height: picture.height, ..shot.about };
        s.editor = None;
        return shots::save_edited(s, Shot { picture, about }, tx);
    };
    editor.saving = true;
    let way = shots::OnTheWay::new();
    let work = move |dir: PathBuf| {
        let _way = way;
        let picture = marks.finish(&shot.picture, fonts());
        let path = save::save_edited(&picture, &original, quality, replace)?;
        let about = names::Shot { width: picture.width, height: picture.height, ..shot.about };
        // It's saved; the library finds it by itself if this doesn't work.
        let add = |mut catalog| shelf::add(&mut catalog, &path, &about, reads, &rules);
        if let Err(why) = Catalog::open(&dir).and_then(add) {
            eprintln!("broshot: the library doesn't know {} yet: {why}", path.display());
        }
        Ok(path)
    };
    s.jobs.run("save edited", work, move |s, saved, tx| match saved {
        Ok(path) => {
            s.editor = None;
            library::changed(s);
            s.reader.look();
            s.done(if replace { "Original replaced" } else { "Copy saved" }, tx);
            viewer::open_file(s, path);
        }
        Err(why) => {
            if let Some(editor) = &mut s.editor {
                (editor.saving, editor.saved) = (false, Marks::default());
            }
            s.fail("The picture wasn't saved", why, tx);
        }
    });
}

/// Copies the picture with its marks.
fn copy(s: &mut App) {
    let Some(editor) = &mut s.editor else { return };
    editor.end_typing();
    let (Some(shot), marks) = (editor.shot.clone(), editor.history.now.clone()) else { return };
    let work = move |_| clipboard::copy(Some(&marks.finish(&shot.picture, fonts())), None);
    s.jobs.run("copy edited", work, |s, copied, tx| match copied {
        Ok(()) => s.done("Picture copied", tx),
        Err(why) => s.fail("The picture wasn't copied", why, tx),
    });
}

/// Leaves the editor, after asking when something would be lost.
fn leave(s: &mut App) {
    if is_free(s) {
        s.editor = None;
    }
    with(s, |editor| editor.leaving = true);
}

// ── Public API ────────────────────────────
/// Opens a screenshot that was just taken; its `path` when it's saved already. Says whether it did: one that's being
/// edited isn't thrown away for the next.
pub fn open(s: &mut App, shot: Shot, path: Option<PathBuf>) -> bool {
    let free = is_free(s);
    if free {
        s.editor = Some(State::new(Some(shot), path));
    }
    free
}

/// Opens a screenshot by its file.
pub fn open_file(s: &mut App, path: PathBuf) {
    if !is_free(s) {
        return;
    }
    s.editor = Some(State::new(None, Some(path.clone())));
    let own = path.clone();
    s.jobs.run(
        "open editor",
        move |dir| read(&dir, &path),
        move |s, shot, _| {
            if let Some(editor) = s.editor.as_mut().filter(|editor| editor.path.as_ref() == Some(&own)) {
                match shot {
                    Ok(shot) => editor.put(shot),
                    Err(why) => editor.error = Some(why),
                }
            }
        },
    );
}

/// A key while the editor is open. Those of a text being typed stay its own, but for Escape and Ctrl+S.
pub fn key(s: &mut App, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(editor) = &mut s.editor else { return false };
    if editor.leaving || editor.saving {
        return false;
    }
    let typing = editor.typing.is_some();
    let command = |letter: char| event.is_command(letter);
    match event.key {
        Key::Escape if typing => editor.typing = None,
        Key::Escape if editor.picked.is_some() => editor.picked = None,
        Key::Escape => leave(s),
        _ if command('s') => save(s, false, tx),
        _ if typing => return false,
        Key::Delete | Key::Backspace => editor.remove(),
        _ if command('z') && event.mods.shift => editor.redo(),
        _ if command('z') => editor.undo(),
        _ if command('y') => editor.redo(),
        _ if command('c') => copy(s),
        _ => return false,
    }
    true
}

/// Draws what changed, and gives a new text the keyboard.
pub fn poll(s: &mut App, _: f64, tx: &mut Tx) {
    let Some(editor) = &mut s.editor else { return };
    if std::mem::take(&mut editor.focus) {
        // Its field is there after the next frame.
        tx.focus(TYPING, true);
        Wake::Editor.after(tx, 0.0);
    }
    let marks = editor.showing();
    if editor.shot.is_some() && editor.drawn.as_ref() != Some(&marks) {
        let picture = marks.draw(&editor.base, fonts(), editor.share);
        editor.shown.set(picture.width, picture.height, picture.rgba);
        editor.drawn = Some(marks);
    }
}

#[cfg(any(test, debug_assertions))]
impl State {
    /// An open screenshot with these marks, for scenes.
    pub fn pretend(picture: Picture, path: PathBuf, marks: Vec<Mark>, tool: Tool, crop: Option<Area>) -> State {
        let about = names::Shot {
            taken: Local::now(),
            app: String::new(),
            title: String::new(),
            width: picture.width,
            height: picture.height,
        };
        let mut state = State::new(Some(Shot { picture: Arc::new(picture), about }), Some(path));
        state.history.change(|now| (now.marks, now.crop) = (marks, crop));
        state.tool = tool;
        let marks = state.showing();
        let picture = marks.draw(&state.base, fonts(), state.share);
        state.shown.set(picture.width, picture.height, picture.rgba);
        state.drawn = Some(marks);
        state
    }
}

#[cfg(test)]
mod tests;
