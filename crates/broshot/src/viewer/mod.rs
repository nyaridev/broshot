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
use crate::wake::Wake;

pub use view::view;

// ── Constants ─────────────────────────────
/// Where the large picture is decoded. It's waited for off the window's thread, so nothing needs waking.
static IMAGES: LazyLock<ImageCache> = LazyLock::new(|| ImageCache::new(Arc::new(|| {})));

/// How long the lines Mirage read stay marked after it's done, in seconds.
const MARKED: f64 = 0.9;

// ── Types ─────────────────────────────────
pub struct State {
    pub id: i64,
    /// The screenshot as it was when it was read; the library may already know more.
    path: PathBuf,
    modified: i64,
    shows: Shows,
    /// What Mirage said of it; none until it does.
    reading: Option<Arc<Reading>>,
    /// Mirage is still reading it, so there's more to come.
    partial: bool,
    /// Until when the lines are marked that came while it was open, after the last of them.
    marked: Option<f64>,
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

/// Reads what the catalog has of it. `over` says that Mirage is done with it, for better or worse.
fn load_reading(s: &mut App, over: bool) {
    let Some(id) = s.viewer.as_ref().map(|viewer| viewer.id) else { return };
    s.jobs.run(
        "open reading",
        move |dir| Catalog::open(&dir)?.reading(id),
        move |s, reading, tx| {
            let reading = reading.ok().flatten().map(Arc::new);
            if let Some(viewer) = s.viewer.as_mut().filter(|viewer| viewer.id == id) {
                viewer.take(reading, over, tx);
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
        partial: false,
        marked: None,
        boxes,
        lit: None,
        tag: TextEdit::new(""),
    });
    load_picture(s);
    let so_far = s.reader.open(Some(entry.id), entry.state == Standing::Waiting);
    if let Some(viewer) = &mut s.viewer {
        (viewer.partial, viewer.reading) = (so_far.is_some(), so_far);
    }
    load_reading(s, false);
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
    (viewer.reading, viewer.partial, viewer.lit) = (None, false, None);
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
        s.reader.open(None, false);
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
        load_reading(s, true);
    }
}

/// Mirage reads a screenshot, and knows this much of it now.
pub fn reads(s: &mut App, id: i64, reading: Arc<Reading>, tx: &mut Tx) {
    let Some(viewer) = s.viewer.as_mut().filter(|viewer| viewer.id == id) else { return };
    // One that began anew says again what's there already.
    let much = |reading: &Reading| (reading.lines.len(), reading.objects.len() + reading.description.len());
    if viewer.reading.as_ref().is_none_or(|now| viewer.partial && much(now) <= much(&reading)) {
        (viewer.reading, viewer.partial) = (Some(reading), true);
        tx.animated();
    }
}

/// Whether Mirage reads this one, which is open or in the library, now or soon.
pub fn is_reading(s: &App, id: i64) -> bool {
    let waits = s.library.entry(id).is_some_and(|entry| entry.state == Standing::Waiting);
    let open = s.viewer.as_ref().filter(|viewer| viewer.id == id);
    s.settings.mirage.on && open.map_or(waits, |viewer| viewer.partial || waits && viewer.reading.is_none())
}

/// The marks on what Mirage read go when they're due; says whether they did.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let Some(viewer) = &mut s.viewer else { return false };
    let Some(until) = viewer.marked else { return false };
    if now < until {
        Wake::Viewer.after(tx, until - now);
        return false;
    }
    viewer.marked = None;
    tx.animated();
    true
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
    /// Takes over what the catalog has. While Mirage reads that's nothing yet, and what's shown stays.
    fn take(&mut self, reading: Option<Arc<Reading>>, over: bool, tx: &mut Tx) {
        if reading.is_none() && self.partial && !over {
            return;
        }
        if self.partial {
            self.marked = reading.is_some().then(|| tx.clock() + MARKED);
            tx.animated();
        }
        (self.reading, self.partial, self.lit) = (reading, false, None);
    }

    /// Mirage is still reading it, and knows this much.
    #[cfg(any(test, debug_assertions))]
    pub fn half(mut self, so_far: Reading) -> State {
        (self.reading, self.partial) = (Some(Arc::new(so_far)), true);
        self
    }

    /// Mirage said the last of it.
    #[cfg(any(test, debug_assertions))]
    pub fn finish(&mut self, reading: Reading, tx: &mut Tx) {
        self.take(Some(Arc::new(reading)), true, tx);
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
            partial: false,
            marked: None,
            boxes,
            lit: None,
            tag: TextEdit::new(""),
        }
    }
}

#[cfg(test)]
mod tests;
