//! Library: every screenshot in the chosen folders, with a search and filters. The catalog is read in the background and
//! kept in memory, so typing never waits for a disk; what's found is worked out when the question or the library changes.

mod view;

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};

use broshot_core::catalog::{Catalog, Entry};
use broshot_core::library::{self as shelf, Library, Query};
use broshot_core::{Picture, mirage};
use chrono::{Duration, Local};
use iro_ui::rune::{TextEdit, Tx};

use crate::app::{App, View};
use crate::shell::page;
use crate::wake::Wake;
use crate::{clipboard, config, viewer};

pub use view::{question, view};

// ── Constants ─────────────────────────────
/// The library is read again at most this often while Mirage goes through many screenshots, in seconds.
const EVERY: f64 = 2.0;
/// How long a tile that's new in its place may take to fade in, in seconds.
const FADES: f64 = 0.5;
/// The folders are looked at again at most this often when the window comes to the front, in seconds.
const LOOKS: f64 = 5.0;

// ── Types ─────────────────────────────────
/// How far back the library goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum When {
    #[default]
    Any,
    Today,
    Week,
    Month,
    Year,
}

#[derive(Default)]
pub struct State {
    shelf: Library,
    pub loaded: bool,
    /// Why the library couldn't be read.
    error: Option<String>,
    search: TextEdit,
    app: Option<String>,
    tag: Option<String>,
    when: When,
    oldest_first: bool,
    /// What `found` answers, and the answer: the places of those that fit, and how many of them fit exactly.
    asked: Option<Query>,
    found: Vec<u32>,
    exact: usize,
    /// The screenshots found, by their ids, and what the last answer had in those places. A tile that wasn't there before
    /// fades in, until `faded`.
    ids: Vec<i64>,
    before: Option<Vec<i64>>,
    faded: Option<f64>,
    /// It's being read; it's to be read again, and the folders with it; when that was done last.
    working: bool,
    wanted: bool,
    look: bool,
    done: f64,
    looked: Option<f64>,
    /// Broshot changed something itself, which shows without a wait.
    urgent: bool,
    /// How many wait for Mirage, and how many nobody asked it to read.
    left: (usize, usize),
    /// The screenshot whose text is copied as soon as Mirage has read all of it.
    copies: Option<i64>,
    /// The screenshot that's asked about before it goes to the trash.
    pub deleting: Option<i64>,
}

// ── Private helpers ───────────────────────
impl When {
    pub const ALL: [(When, &str); 5] = [
        (When::Any, "Any time"),
        (When::Today, "Today"),
        (When::Week, "Last 7 days"),
        (When::Month, "Last 30 days"),
        (When::Year, "Last year"),
    ];

    /// The first moment that counts, unix seconds.
    fn since(self) -> Option<i64> {
        let days = match self {
            When::Any => return None,
            When::Today => 0,
            When::Week => 6,
            When::Month => 29,
            When::Year => 364,
        };
        let day = (Local::now() - Duration::days(days)).date_naive().and_hms_opt(0, 0, 0)?;
        // The night a clock is put forward can have no midnight; the day before is close enough.
        day.and_local_timezone(Local).earliest().map(|at| at.timestamp())
    }
}

impl State {
    fn query(&self) -> Query {
        Query {
            search: self.search.text.clone(),
            app: self.app.clone(),
            tag: self.tag.clone(),
            since: self.when.since(),
            oldest_first: self.oldest_first,
        }
    }

    /// Something narrows what's shown.
    fn narrowed(&self) -> bool {
        self.query() != Query { oldest_first: self.oldest_first, ..Query::default() }
    }

    /// Answers the question as it is now; says whether there's a new answer.
    fn find(&mut self) -> bool {
        let query = self.query();
        if self.asked.as_ref() == Some(&query) {
            return false;
        }
        (self.found, self.exact) = self.shelf.find(&query);
        self.asked = Some(query);
        let ids: Vec<i64> = self.found().map(|entry| entry.id).collect();
        if ids != self.ids {
            let before = std::mem::replace(&mut self.ids, ids);
            // The first answer isn't a change: nothing was shown before it.
            (self.before, self.faded) = ((!before.is_empty()).then_some(before), None);
        }
        true
    }

    /// Whether the last change put another screenshot in this place.
    fn new_in(&self, place: usize) -> bool {
        self.before.as_ref().is_some_and(|before| before.get(place) != self.ids.get(place))
    }

    fn put(&mut self, shelf: Library) {
        (self.shelf, self.loaded, self.error, self.asked) = (shelf, true, None, None);
        // A filter by something that's gone would show nothing, without a word.
        let there = |name: &Option<String>, all: &[(String, usize)]| {
            name.clone().filter(|name| all.iter().any(|(one, _)| one == name))
        };
        (self.app, self.tag) = (there(&self.app, &self.shelf.apps), there(&self.tag, &self.shelf.tags));
        self.find();
    }

    /// Every screenshot, the newest first.
    pub fn newest(&self) -> impl Iterator<Item = &Entry> {
        self.shelf.entries.iter()
    }

    pub fn entry(&self, id: i64) -> Option<&Entry> {
        self.shelf.entries.iter().find(|entry| entry.id == id)
    }

    pub fn at(&self, path: &Path) -> Option<&Entry> {
        self.shelf.entries.iter().find(|entry| entry.path == path)
    }

    /// The screenshots found, in their order.
    pub fn found(&self) -> impl Iterator<Item = &Entry> {
        self.found.iter().map(|at| &self.shelf.entries[*at as usize])
    }

    #[cfg(any(test, debug_assertions))]
    pub fn pretend(&mut self, shelf: Library, left: (usize, usize)) {
        self.put(shelf);
        self.left = left;
    }

    #[cfg(any(test, debug_assertions))]
    pub fn pretend_search(&mut self, search: &str) {
        self.search = TextEdit::new(search);
        self.find();
    }
}

/// Reads the catalog, after bringing it in line with the folders when they're to be looked at.
fn read(s: &mut App) {
    let look = std::mem::take(&mut s.library.look);
    (s.library.working, s.library.wanted, s.library.urgent) = (true, false, false);
    let (mut folders, rules) = (s.settings.folders(), s.settings.mirage.rules.clone());
    let loaded = s.library.loaded;
    let work = move |dir: PathBuf| {
        let safe = config::safe(&dir);
        if safe.is_dir() {
            folders.push(safe);
        }
        let mut catalog = Catalog::open(&dir)?;
        let changed = look && shelf::scan(&mut catalog, &folders, &rules)?;
        // Coming to the front looks at the folders, which mostly are as they were.
        let load = changed || !look || !loaded;
        Ok((if load { Some(Library::load(&catalog)?) } else { None }, catalog.left()?))
    };
    s.jobs.run("read the library", work, |s, read, tx| {
        (s.library.working, s.library.done) = (false, tx.clock());
        match read {
            Ok((shelf, left)) => {
                s.library.left = left;
                if let Some(shelf) = shelf {
                    // A new screenshot steps in; without this Rune shows what no click caused at once.
                    tx.animated();
                    s.library.put(shelf);
                    viewer::refresh(s);
                }
            }
            Err(why) => s.library.error = Some(why),
        }
    });
}

/// Does something with the catalog in the background and shows it.
pub fn change(
    s: &mut App,
    failed: &'static str,
    act: impl FnOnce(&mut Catalog) -> Result<(), String> + Send + 'static,
) {
    let work = move |dir: PathBuf| act(&mut Catalog::open(&dir)?);
    s.jobs.run("change the library", work, move |s, done, tx| {
        if let Err(why) = done {
            s.fail(failed, why, tx);
        }
        changed(s);
    });
}

// ── Public API ────────────────────────────
/// Looks at the folders again.
pub fn look(s: &mut App) {
    s.library.look = true;
}

/// The catalog changed.
pub fn changed(s: &mut App) {
    (s.library.wanted, s.library.urgent) = (true, true);
}

/// Mirage read a screenshot, one of many maybe.
pub fn was_read(s: &mut App, id: i64) {
    s.library.wanted = true;
    s.library.left.0 = s.library.left.0.saturating_sub(1);
    viewer::was_read(s, id);
    if s.library.copies.take_if(|copies| *copies == id).is_some() {
        copy_all_text(s, id);
    }
}

/// Reads the library when it's due, and answers what's asked; says whether that changed.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let library = &mut s.library;
    // It was looked at a moment ago.
    library.look &= library.urgent || library.looked.is_none_or(|at| now - at >= LOOKS);
    if (library.wanted || library.look) && !library.working && s.jobs.window().is_some() {
        let due = library.done + EVERY;
        if library.loaded && !library.urgent && !library.look && now < due {
            Wake::Library.after(tx, due - now);
        } else {
            if library.look {
                library.looked = Some(now);
            }
            read(s);
        }
    }
    let found = s.library.find();
    // Rows that are scrolled to later were there all along.
    if s.library.before.is_some() && now >= *s.library.faded.get_or_insert(now + FADES) {
        (s.library.before, s.library.faded) = (None, None);
    }
    if found && s.view == View::Library {
        page::to_top(View::Library, tx);
    }
    found
}

/// Has everything read that Mirage hasn't yet.
pub fn read_rest(s: &mut App) {
    s.library.left = (s.library.left.0 + s.library.left.1, 0);
    s.jobs.run(
        "read the rest",
        |dir| Catalog::open(&dir)?.read_rest(),
        |s, asked, tx| {
            match asked {
                Ok(_) => s.reader.look(),
                Err(why) => s.fail("Mirage didn't start", why, tx),
            }
            changed(s);
        },
    );
}

/// Copies a screenshot's picture.
pub fn copy_picture(s: &mut App, path: PathBuf) {
    let work = move |_| clipboard::copy(Some(&Picture::read(&path)?), None);
    s.jobs.run("copy picture", work, |s, copied, tx| match copied {
        Ok(()) => s.done("Picture copied", tx),
        Err(why) => s.fail("The picture wasn't copied", why, tx),
    });
}

/// Copies all of a screenshot's text, once Mirage has read it all.
pub fn copy_text(s: &mut App, id: i64, tx: &mut Tx) {
    if viewer::is_reading(s, id) {
        s.library.copies = Some(id);
        return s.done("The text is copied when all of it is read", tx);
    }
    copy_all_text(s, id);
}

/// Whether a screenshot's text is copied when it's read.
#[cfg(test)]
pub fn copies(s: &App, id: i64) -> bool {
    s.library.copies == Some(id)
}

fn copy_all_text(s: &mut App, id: i64) {
    let work = move |dir: PathBuf| {
        let reading: Option<mirage::Reading> = Catalog::open(&dir)?.reading(id)?;
        let text = reading.map(|reading| reading.text()).unwrap_or_default();
        if text.is_empty() {
            return Ok(false);
        }
        clipboard::copy(None, Some(&text)).map(|()| true)
    };
    s.jobs.run("copy text", work, |s, copied, tx| match copied {
        Ok(true) => s.done("Text copied", tx),
        Ok(false) => s.fail("No text to copy", "Mirage found none in this screenshot.".into(), tx),
        Err(why) => s.fail("The text wasn't copied", why, tx),
    });
}

/// Puts the screenshot that was asked about into the trash.
fn delete(s: &mut App, tx: &mut Tx) {
    let asked = s.library.deleting.take().and_then(|id| s.library.entry(id));
    let Some((id, path)) = asked.map(|entry| (entry.id, entry.path.clone())) else { return };
    let done = move |s: &mut App, gone: Result<(), iro_ui::rune::TrashError>, tx: &mut Tx| {
        if let Err(why) = gone {
            return s.fail("It wasn't deleted", why.to_string(), tx);
        }
        viewer::gone(s, id);
        s.library.look = true;
        changed(s);
        s.done("Moved to the trash", tx);
    };
    if let Err(why) = tx.trash_paths([path], done) {
        s.fail("It wasn't deleted", why.to_string(), tx);
    }
}

#[cfg(test)]
mod tests;
