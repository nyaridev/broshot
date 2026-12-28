//! Viewer: a screenshot large, in the library's place, with what Mirage found on it: its text can be selected on the
//! picture, its objects have boxes, and its tags can be changed. ← and → go through what the library shows, Escape goes
//! back.

mod layer;
mod view;

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use broshot_core::catalog::{Catalog, Entry, State as Standing};
use broshot_core::mirage::Reading;
use iro_ui::rune::{Image, ImageCache, ImageLimits, Key, KeyEvent, TextEdit, Tx};

use crate::app::{App, View};
use crate::library;

pub use view::view;

// ── Constants ─────────────────────────────
/// Where the large picture is decoded. It's waited for off the window's thread, so nothing needs waking.
static IMAGES: LazyLock<ImageCache> = LazyLock::new(|| ImageCache::new(Arc::new(|| {})));

// ── Types ─────────────────────────────────
pub struct State {
    pub id: i64,
    /// The screenshot as it was when it was read; the library may already know more.
    path: PathBuf,
    modified: i64,
    shows: Shows,
    /// All Mirage said of it; none until it's read.
    reading: Option<Arc<Reading>>,
    /// The boxes around the objects show.
    boxes: bool,
    /// The object whose box stands out.
    lit: Option<usize>,
    /// The tag being typed.
    tag: TextEdit,
}

enum Shows {
    Loading,
    Picture(Image),
    Failed(String),
}

// ── Private helpers ───────────────────────
fn load_picture(s: &mut App) {
    let Some(viewer) = &mut s.viewer else { return };
    viewer.shows = Shows::Loading;
    let (id, path) = (viewer.id, viewer.path.clone());
    let decode = move |_| {
        let image = IMAGES.file_with_limits(path, 1600.0, 2.0, ImageLimits::new().with_mips(true));
        image.wait().map_err(|why| why.to_string())?;
        Ok(image)
    };
    s.jobs.run("open screenshot", decode, move |s, image, _| {
        if let Some(viewer) = s.viewer.as_mut().filter(|viewer| viewer.id == id) {
            viewer.shows = image.map_or_else(Shows::Failed, Shows::Picture);
        }
    });
}

fn load_reading(s: &mut App) {
    let Some(id) = s.viewer.as_ref().map(|viewer| viewer.id) else { return };
    s.jobs.run(
        "open reading",
        move |dir| Catalog::open(&dir)?.reading(id),
        move |s, reading, _| {
            if let Some(viewer) = s.viewer.as_mut().filter(|viewer| viewer.id == id) {
                viewer.reading = reading.ok().flatten().map(Arc::new);
                viewer.lit = None;
            }
        },
    );
}

fn show(s: &mut App, entry: &Entry) {
    let boxes = s.viewer.as_ref().is_some_and(|viewer| viewer.boxes);
    s.viewer = Some(State {
        id: entry.id,
        path: entry.path.clone(),
        modified: entry.modified,
        shows: Shows::Loading,
        reading: None,
        boxes,
        lit: None,
        tag: TextEdit::new(""),
    });
    load_picture(s);
    load_reading(s);
}

/// The place of the one that shows among those the library found, and how many these are.
fn place(s: &App, id: i64) -> Option<(usize, usize)> {
    let at = s.library.found().position(|entry| entry.id == id)?;
    Some((at, s.library.found().count()))
}

/// Goes to the next screenshot, or the one before.
fn step(s: &mut App, by: isize) {
    let Some((at, _)) = s.viewer.as_ref().and_then(|viewer| place(s, viewer.id)) else { return };
    let to = at.checked_add_signed(by).and_then(|to| s.library.found().nth(to)).cloned();
    if let Some(entry) = to {
        show(s, &entry);
    }
}

/// Adds the typed tag.
fn add_tag(s: &mut App) {
    let Some(viewer) = &mut s.viewer else { return };
    let (id, tag) = (viewer.id, viewer.tag.text.trim().to_string());
    viewer.tag.replace_text("");
    if !tag.is_empty() {
        library::change(s, "The tag wasn't added", move |catalog| catalog.add_tag(id, &tag));
    }
}

fn remove_tag(s: &mut App, tag: String) {
    if let Some(id) = s.viewer.as_ref().map(|viewer| viewer.id) {
        library::change(s, "The tag wasn't removed", move |catalog| catalog.remove_tag(id, &tag));
    }
}

fn read_again(s: &mut App) {
    let Some(viewer) = &mut s.viewer else { return };
    (viewer.reading, viewer.lit) = (None, None);
    let id = viewer.id;
    let ask = move |dir: PathBuf| Catalog::open(&dir)?.read_again(id);
    s.jobs.run("read again", ask, |s, asked, tx| {
        match asked {
            Ok(()) => s.reader.look(),
            Err(why) => s.fail("Mirage didn't start", why, tx),
        }
        library::changed(s);
    });
}

// ── Public API ────────────────────────────
/// Shows a screenshot of the library.
pub fn open(s: &mut App, id: i64) {
    let Some(entry) = s.library.entry(id).cloned() else { return };
    (s.view, s.arrived) = (View::Library, false);
    show(s, &entry);
}

/// Shows the screenshot at `path`, also one the library doesn't have in memory yet.
pub fn open_file(s: &mut App, path: PathBuf) {
    s.view = View::Library;
    if let Some(id) = s.library.at(&path).map(|entry| entry.id) {
        return open(s, id);
    }
    let own = path.clone();
    s.jobs.run(
        "find screenshot",
        move |dir| Catalog::open(&dir)?.entry(&own),
        |s, entry, _| {
            if let Ok(Some(entry)) = entry {
                show(s, &entry);
            }
        },
    );
}

/// Back to the library, where it was left.
pub fn close(s: &mut App) {
    if s.viewer.take().is_some() {
        s.arrived = true;
    }
}

/// The library was read again: a screenshot that changed shows as it is now.
pub fn refresh(s: &mut App) {
    let Some(viewer) = &s.viewer else { return };
    let changed = s.library.entry(viewer.id).filter(|entry| entry.modified != viewer.modified).cloned();
    if let Some(entry) = changed {
        show(s, &entry);
    }
}

/// Mirage read a screenshot.
pub fn was_read(s: &mut App, id: i64) {
    if s.viewer.as_ref().is_some_and(|viewer| viewer.id == id) {
        load_reading(s);
    }
}

/// A screenshot was deleted: the next one takes its place, or the library.
pub fn gone(s: &mut App, id: i64) {
    if s.viewer.as_ref().is_none_or(|viewer| viewer.id != id) {
        return;
    }
    let last = place(s, id).is_none_or(|(at, count)| at + 1 >= count);
    step(s, if last { -1 } else { 1 });
    if s.viewer.as_ref().is_some_and(|viewer| viewer.id == id) {
        close(s);
    }
}

/// A key while the viewer is open; those of a text field stay its own.
pub fn key(s: &mut App, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.viewer.is_none() || s.view != View::Library {
        return false;
    }
    let typing = tx.focused().is_some_and(|key| key == "new-tag");
    match event.key {
        Key::Escape => close(s),
        Key::Left if !typing => step(s, -1),
        Key::Right if !typing => step(s, 1),
        Key::Delete if !typing => s.library.deleting = s.viewer.as_ref().map(|viewer| viewer.id),
        _ => return false,
    }
    true
}

impl State {
    /// Mirage reads it now or soon.
    fn is_waiting(&self, s: &App) -> bool {
        let waits = s.library.entry(self.id).is_some_and(|entry| entry.state == Standing::Waiting);
        waits && self.reading.is_none() && s.settings.mirage.on
    }

    #[cfg(any(test, debug_assertions))]
    pub fn pretend(entry: &Entry, picture: &broshot_core::Picture, reading: Reading, boxes: bool) -> State {
        let image = IMAGES.rgba(picture.width, picture.height, picture.rgba.clone());
        let _ = image.wait();
        State {
            id: entry.id,
            path: entry.path.clone(),
            modified: entry.modified,
            shows: Shows::Picture(image),
            reading: Some(Arc::new(reading)),
            boxes,
            lit: None,
            tag: TextEdit::new(""),
        }
    }
}

#[cfg(test)]
mod tests;
