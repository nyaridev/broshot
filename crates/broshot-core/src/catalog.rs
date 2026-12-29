//! Catalog: the SQLite database `library.db` in the app's own folder: what's known of each screenshot, its tags and what
//! Mirage read. The screenshots stay ordinary files, and nearly all of this can be read from them again. Only the tags
//! the user added or took away exist nowhere else, so no row is ever deleted: a file that's gone keeps its row, and has
//! its tags again once it's back.

// ── Imports ───────────────────────────────
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::mirage::Reading;

// ── Constants ─────────────────────────────
const FILE: &str = "library.db";
/// How often Mirage gets to try a screenshot it failed on: a crash may be the picture's fault.
pub const TRIES: u32 = 2;

/// Entry `n` moves the schema from version `n` to `n + 1`. Only ever append: shipped entries never change.
const MIGRATIONS: &[&str] = &["
    CREATE TABLE shots (
        id          INTEGER PRIMARY KEY,
        path        TEXT NOT NULL UNIQUE,
        present     INTEGER NOT NULL DEFAULT 1, -- the file is there
        bytes       INTEGER NOT NULL,
        modified    INTEGER NOT NULL,           -- the file's, unix milliseconds
        taken       INTEGER NOT NULL,           -- unix seconds
        width       INTEGER NOT NULL,
        height      INTEGER NOT NULL,
        app         TEXT NOT NULL,
        title       TEXT NOT NULL,
        state       INTEGER NOT NULL DEFAULT 0, -- `State`
        tries       INTEGER NOT NULL DEFAULT 0, -- how often Mirage failed on it
        text        TEXT NOT NULL DEFAULT '',
        objects     TEXT NOT NULL DEFAULT '',   -- their names, for searching
        description TEXT NOT NULL DEFAULT '',
        reading     TEXT                        -- all Mirage said, as JSON
    );
    CREATE INDEX shots_by_time ON shots (present, taken);
    CREATE TABLE tags (
        shot   INTEGER NOT NULL REFERENCES shots (id),
        tag    TEXT NOT NULL,
        source INTEGER NOT NULL,                -- 0 automatic, 1 by hand, 2 taken away
        PRIMARY KEY (shot, tag)
    ) WITHOUT ROWID;
"];

const AUTOMATIC: i64 = 0;
const BY_HAND: i64 = 1;
const TAKEN_AWAY: i64 = 2;

// ── Types ─────────────────────────────────
/// How far Mirage is with a screenshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// It was in a folder before Broshot was, or Mirage was off: read once the user asks.
    #[default]
    Unread,
    /// It waits to be read.
    Waiting,
    Read,
    Failed,
}

/// A screenshot as the library shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub path: PathBuf,
    pub bytes: u64,
    pub modified: i64,
    pub taken: i64,
    pub width: u32,
    pub height: u32,
    pub app: String,
    pub title: String,
    pub state: State,
    pub description: String,
    pub tags: Vec<String>,
}

/// A file as it's on the disk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub bytes: u64,
    pub modified: i64,
}

/// What's known of a file that's new to the catalog.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct New {
    pub found: Found,
    pub taken: i64,
    pub size: (u32, u32),
    pub app: String,
    pub title: String,
    pub waiting: bool,
}

pub struct Catalog {
    db: Connection,
}

// ── Private helpers ───────────────────────
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn wrong(error: rusqlite::Error) -> String {
    format!("The library's database: {error}")
}

fn state(number: i64) -> State {
    match number {
        1 => State::Waiting,
        2 => State::Read,
        3 => State::Failed,
        _ => State::Unread,
    }
}

fn migrate(db: &mut Connection) -> Result<(), String> {
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0)).map_err(wrong)?;
    let applied = usize::try_from(version).unwrap_or(usize::MAX);
    if applied > MIGRATIONS.len() {
        return Err("This library was made by a newer Broshot. Update Broshot to open it.".into());
    }
    for (at, sql) in MIGRATIONS.iter().enumerate().skip(applied) {
        let change = db.transaction().map_err(wrong)?;
        change.execute_batch(sql).map_err(wrong)?;
        change.pragma_update(None, "user_version", (at + 1) as i64).map_err(wrong)?;
        change.commit().map_err(wrong)?;
    }
    Ok(())
}

const COLUMNS: &str = "id, path, bytes, modified, taken, width, height, app, title, state, description";

fn entry(row: &Row) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: row.get(0)?,
        path: PathBuf::from(row.get::<_, String>(1)?),
        bytes: row.get::<_, i64>(2)?.unsigned_abs(),
        modified: row.get(3)?,
        taken: row.get(4)?,
        width: row.get(5)?,
        height: row.get(6)?,
        app: row.get(7)?,
        title: row.get(8)?,
        state: state(row.get(9)?),
        description: row.get(10)?,
        tags: Vec::new(),
    })
}

// ── Public API ────────────────────────────
impl Catalog {
    /// Opens the catalog in `dir`, making it or bringing it up to date.
    pub fn open(dir: &Path) -> Result<Catalog, String> {
        std::fs::create_dir_all(dir).map_err(|error| format!("Can't make {}: {error}", dir.display()))?;
        let mut db = Connection::open(dir.join(FILE)).map_err(wrong)?;
        // Several jobs open it side by side: readers never wait, and a writer waits for the one before it.
        db.busy_timeout(Duration::from_secs(10)).map_err(wrong)?;
        db.pragma_update(None, "journal_mode", "wal").map_err(wrong)?;
        db.pragma_update(None, "synchronous", "normal").map_err(wrong)?;
        migrate(&mut db)?;
        Ok(Catalog { db })
    }

    /// Every file the catalog knows, by path: its size, when it changed, and whether it was there.
    pub fn known(&self) -> Result<HashMap<PathBuf, (Found, bool)>, String> {
        let mut rows = self.db.prepare("SELECT path, bytes, modified, present FROM shots").map_err(wrong)?;
        let rows = rows.query_map([], |row| {
            let path = PathBuf::from(row.get::<_, String>(0)?);
            let found =
                Found { path: path.clone(), bytes: row.get::<_, i64>(1)?.unsigned_abs(), modified: row.get(2)? };
            Ok((path, (found, row.get(3)?)))
        });
        rows.map_err(wrong)?.collect::<Result<_, _>>().map_err(wrong)
    }

    /// Adds files, or brings what's known of them up to date when they changed; tags by hand stay. One that's known as it
    /// is stays as it is, unless it's to be read: a look at the folders may find a screenshot that was added meanwhile.
    /// `gone` aren't there any more.
    pub fn update(&mut self, new: &[New], gone: &[PathBuf]) -> Result<(), String> {
        let change = self.db.transaction().map_err(wrong)?;
        {
            let mut put = change
                .prepare(
                    "INSERT INTO shots (path, bytes, modified, taken, width, height, app, title, state)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                     ON CONFLICT (path) DO UPDATE SET present = 1, bytes = ?2, modified = ?3, taken = ?4, width = ?5,
                        height = ?6, app = iif(?7 = '', app, ?7), title = iif(?8 = '', title, ?8), state = ?9,
                        tries = 0, text = '', objects = '', description = '', reading = NULL
                     WHERE modified <> ?3 OR bytes <> ?2 OR present = 0 OR ?9 = 1",
                )
                .map_err(wrong)?;
            for one in new {
                let (path, bytes) = (text(&one.found.path), one.found.bytes.cast_signed());
                let values = params![
                    path,
                    bytes,
                    one.found.modified,
                    one.taken,
                    one.size.0,
                    one.size.1,
                    one.app,
                    one.title,
                    i64::from(one.waiting)
                ];
                put.execute(values).map_err(wrong)?;
            }
            let mut miss = change.prepare("UPDATE shots SET present = 0 WHERE path = ?1").map_err(wrong)?;
            for path in gone {
                miss.execute([text(path)]).map_err(wrong)?;
            }
        }
        change.commit().map_err(wrong)
    }

    /// Files that are back as they were: all that's known of them counts again.
    pub fn back(&mut self, paths: &[PathBuf]) -> Result<(), String> {
        let change = self.db.transaction().map_err(wrong)?;
        for path in paths {
            change.execute("UPDATE shots SET present = 1 WHERE path = ?1", [text(path)]).map_err(wrong)?;
        }
        change.commit().map_err(wrong)
    }

    /// A file that was moved or renamed keeps its row.
    pub fn moved(&mut self, from: &Path, to: &Path) -> Result<(), String> {
        let sql = "UPDATE OR IGNORE shots SET path = ?2, present = 1 WHERE path = ?1";
        self.db.execute(sql, [text(from), text(to)]).map(drop).map_err(wrong)
    }

    /// Every screenshot that's there, the newest first, with its tags.
    pub fn entries(&self) -> Result<Vec<Entry>, String> {
        let sql = format!("SELECT {COLUMNS} FROM shots WHERE present = 1 ORDER BY taken DESC, id DESC");
        let mut rows = self.db.prepare(&sql).map_err(wrong)?;
        let entries = rows.query_map([], entry).map_err(wrong)?.collect::<Result<Vec<_>, _>>();
        let mut entries = entries.map_err(wrong)?;
        let mut tags: HashMap<i64, Vec<String>> = HashMap::new();
        let mut rows = self.db.prepare("SELECT shot, tag FROM tags WHERE source < 2 ORDER BY tag").map_err(wrong)?;
        let rows = rows.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))).map_err(wrong)?;
        for row in rows {
            let (shot, tag) = row.map_err(wrong)?;
            tags.entry(shot).or_default().push(tag);
        }
        for entry in &mut entries {
            entry.tags = tags.remove(&entry.id).unwrap_or_default();
        }
        Ok(entries)
    }

    /// The one screenshot at `path`, there or not.
    pub fn entry(&self, path: &Path) -> Result<Option<Entry>, String> {
        let sql = format!("SELECT {COLUMNS} FROM shots WHERE path = ?1");
        let found = self.db.query_row(&sql, [text(path)], entry).optional().map_err(wrong)?;
        let Some(mut entry) = found else { return Ok(None) };
        entry.tags = self.tags(entry.id)?;
        Ok(Some(entry))
    }

    /// Hands each screenshot's id with its text and the names of its objects to `each`.
    pub fn texts(&self, mut each: impl FnMut(i64, &str, &str)) -> Result<(), String> {
        let mut rows = self.db.prepare("SELECT id, text, objects FROM shots WHERE present = 1").map_err(wrong)?;
        let mut rows = rows.query([]).map_err(wrong)?;
        while let Some(row) = rows.next().map_err(wrong)? {
            let said = |at| row.get_ref(at).ok().and_then(|value| value.as_str().ok()).unwrap_or_default();
            each(row.get(0).map_err(wrong)?, said(1), said(2));
        }
        Ok(())
    }

    /// All Mirage said of a screenshot; none until it was read.
    pub fn reading(&self, id: i64) -> Result<Option<Reading>, String> {
        let sql = "SELECT reading FROM shots WHERE id = ?1";
        let saved: Option<Option<String>> = self.db.query_row(sql, [id], |row| row.get(0)).optional().map_err(wrong)?;
        Ok(saved.flatten().and_then(|saved| serde_json::from_str(&saved).ok()))
    }

    /// Keeps what Mirage said of a screenshot, unless the file changed meanwhile: what a blur hides mustn't come back.
    pub fn keep_reading(&mut self, entry: &Entry, reading: &Reading) -> Result<(), String> {
        let json = serde_json::to_string(reading).map_err(|error| error.to_string())?;
        let objects: Vec<&str> = reading.named().into_iter().map(|(name, _)| name).collect();
        let sql = "UPDATE shots SET state = 2, tries = 0, text = ?2, objects = ?3, description = ?4, reading = ?5
                   WHERE id = ?1 AND modified = ?6 AND bytes = ?7";
        let (text, objects) = (reading.text(), objects.join("\n"));
        let values =
            params![entry.id, text, objects, reading.description, json, entry.modified, entry.bytes.cast_signed()];
        self.db.execute(sql, values).map(drop).map_err(wrong)
    }

    /// Mirage failed on a screenshot: it waits for another try, until it had them all.
    pub fn failed(&mut self, id: i64) -> Result<(), String> {
        let sql = "UPDATE shots SET tries = tries + 1, state = iif(tries + 1 >= ?2, 3, 1) WHERE id = ?1";
        self.db.execute(sql, params![id, TRIES]).map(drop).map_err(wrong)
    }

    /// Has a screenshot read, again when it was already.
    pub fn read_again(&mut self, id: i64) -> Result<(), String> {
        self.db.execute("UPDATE shots SET state = 1, tries = 0 WHERE id = ?1", [id]).map(drop).map_err(wrong)
    }

    /// Has everything read that wasn't yet; says how many that are.
    pub fn read_rest(&mut self) -> Result<usize, String> {
        let sql = "UPDATE shots SET state = 1, tries = 0 WHERE present = 1 AND state IN (0, 3)";
        self.db.execute(sql, []).map_err(wrong)
    }

    /// The next screenshot that waits for Mirage: the one with the id `first` if it does, then the newest.
    pub fn next_waiting(&self, first: Option<i64>) -> Result<Option<Entry>, String> {
        let sql = format!(
            "SELECT {COLUMNS} FROM shots WHERE present = 1 AND state = 1
             ORDER BY id IS ?1 DESC, tries, taken DESC, id DESC LIMIT 1"
        );
        self.db.query_row(&sql, [first], entry).optional().map_err(wrong)
    }

    /// How many wait for Mirage, and how many nobody asked it to read.
    pub fn left(&self) -> Result<(usize, usize), String> {
        let sql = "SELECT count(*) FILTER (WHERE state = 1), count(*) FILTER (WHERE state IN (0, 3)) FROM shots
                   WHERE present = 1";
        let count = |row: &Row, at| row.get::<_, i64>(at).map(|n| n as usize);
        self.db.query_row(sql, [], |row| Ok((count(row, 0)?, count(row, 1)?))).map_err(wrong)
    }

    pub fn tags(&self, id: i64) -> Result<Vec<String>, String> {
        let mut rows =
            self.db.prepare("SELECT tag FROM tags WHERE shot = ?1 AND source < 2 ORDER BY tag").map_err(wrong)?;
        rows.query_map([id], |row| row.get(0)).map_err(wrong)?.collect::<Result<_, _>>().map_err(wrong)
    }

    /// Gives a screenshot these automatic tags in place of those it had. Tags by hand stay, and one the user took away
    /// stays away.
    pub fn set_automatic(&mut self, id: i64, tags: &[String]) -> Result<(), String> {
        let change = self.db.transaction().map_err(wrong)?;
        change.execute("DELETE FROM tags WHERE shot = ?1 AND source = ?2", [id, AUTOMATIC]).map_err(wrong)?;
        for tag in tags {
            let sql = "INSERT OR IGNORE INTO tags (shot, tag, source) VALUES (?1, ?2, ?3)";
            change.execute(sql, params![id, tag, AUTOMATIC]).map_err(wrong)?;
        }
        change.commit().map_err(wrong)
    }

    /// Adds a tag by hand, also one that was taken away.
    pub fn add_tag(&mut self, id: i64, tag: &str) -> Result<(), String> {
        let sql = "INSERT INTO tags (shot, tag, source) VALUES (?1, ?2, ?3)
                   ON CONFLICT (shot, tag) DO UPDATE SET source = ?3";
        self.db.execute(sql, params![id, tag, BY_HAND]).map(drop).map_err(wrong)
    }

    /// Takes a tag away for good: reading the screenshot again doesn't bring it back.
    pub fn remove_tag(&mut self, id: i64, tag: &str) -> Result<(), String> {
        let sql = "UPDATE tags SET source = ?3 WHERE shot = ?1 AND tag = ?2";
        self.db.execute(sql, params![id, tag, TAKEN_AWAY]).map(drop).map_err(wrong)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirage::Line;

    fn new(path: &str, taken: i64) -> New {
        let found = Found { path: path.into(), bytes: 10, modified: taken * 1000 };
        New { found, taken, size: (8, 6), app: "Notes".into(), title: "List".into(), waiting: true }
    }

    fn paths(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.path.to_str().unwrap()).collect()
    }

    fn reading(text: &str) -> Reading {
        let lines = vec![Line { text: text.into(), area: [0.0; 4], score: 0.5 }];
        Reading { lines, description: "A note".into(), ..Reading::default() }
    }

    #[test]
    fn it_opens_again_and_refuses_a_newer_one() {
        let folder = tempfile::tempdir().unwrap();
        Catalog::open(folder.path()).unwrap().update(&[new("a.png", 1)], &[]).unwrap();
        let catalog = Catalog::open(folder.path()).unwrap();
        assert_eq!(catalog.entries().unwrap().len(), 1);
        catalog.db.pragma_update(None, "user_version", MIGRATIONS.len() as i64 + 1).unwrap();
        assert!(Catalog::open(folder.path()).err().unwrap().contains("newer Broshot"));
    }

    #[test]
    fn a_file_that_goes_and_comes_back_keeps_its_tags() {
        let folder = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open(folder.path()).unwrap();
        catalog.update(&[new("a.png", 1), new("b.png", 2)], &[]).unwrap();
        let first = catalog.entry(Path::new("a.png")).unwrap().unwrap();
        catalog.add_tag(first.id, "mine").unwrap();
        catalog.update(&[], &["a.png".into()]).unwrap();
        assert_eq!(paths(&catalog.entries().unwrap()), ["b.png"]);
        assert!(!catalog.known().unwrap()[Path::new("a.png")].1);
        catalog.back(&["a.png".into()]).unwrap();
        let entries = catalog.entries().unwrap();
        assert_eq!((paths(&entries), &entries[1].tags[..]), (vec!["b.png", "a.png"], &["mine".to_string()][..]));
        catalog.moved(Path::new("a.png"), Path::new("c.png")).unwrap();
        assert_eq!(catalog.entry(Path::new("c.png")).unwrap().unwrap().tags, ["mine"]);
    }

    #[test]
    fn a_tag_that_was_taken_away_stays_away() {
        let folder = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open(folder.path()).unwrap();
        catalog.update(&[new("a.png", 1)], &[]).unwrap();
        let id = catalog.entries().unwrap()[0].id;
        let tags = |tags: &[&str]| tags.iter().map(ToString::to_string).collect::<Vec<_>>();
        catalog.set_automatic(id, &tags(&["notes", "cat"])).unwrap();
        catalog.remove_tag(id, "cat").unwrap();
        catalog.add_tag(id, "mine").unwrap();
        catalog.set_automatic(id, &tags(&["cat", "dog", "mine"])).unwrap();
        assert_eq!(catalog.tags(id).unwrap(), ["dog", "mine"], "and one that no longer fits goes");
        catalog.set_automatic(id, &[]).unwrap();
        assert_eq!(catalog.tags(id).unwrap(), ["mine"]);
        catalog.add_tag(id, "cat").unwrap();
        assert_eq!(catalog.entries().unwrap()[0].tags, ["cat", "mine"], "the user may add it again");
    }

    #[test]
    fn mirage_gets_the_newest_first_and_a_few_tries() {
        let folder = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open(folder.path()).unwrap();
        let old = New { waiting: false, ..new("old.png", 1) };
        catalog.update(&[old, new("a.png", 2), new("b.png", 3)], &[]).unwrap();
        assert_eq!(catalog.left().unwrap(), (2, 1));
        let next = |catalog: &Catalog| catalog.next_waiting(None).unwrap().map(|entry| (entry.id, entry.path));
        let whole = |catalog: &Catalog, path: &str| catalog.entry(Path::new(path)).unwrap().unwrap();
        let first = |id| catalog.next_waiting(Some(id)).unwrap().map(|entry| entry.path);
        assert_eq!(first(whole(&catalog, "a.png").id), Some("a.png".into()), "the open one goes before it");
        assert_eq!(first(whole(&catalog, "old.png").id), Some("b.png".into()), "that one doesn't wait");
        let (b, path) = next(&catalog).unwrap();
        assert_eq!(path, Path::new("b.png"));
        catalog.failed(b).unwrap();
        let (a, path) = next(&catalog).unwrap();
        assert_eq!(path, Path::new("a.png"), "one that failed goes to the end");
        let entry = whole(&catalog, "a.png");
        catalog.keep_reading(&entry, &reading("Hello")).unwrap();
        catalog.failed(b).unwrap();
        assert_eq!((next(&catalog), catalog.left().unwrap()), (None, (0, 2)));
        assert_eq!(catalog.reading(a).unwrap().unwrap().text(), "Hello");
        assert_eq!(catalog.read_rest().unwrap(), 2);
        catalog.read_again(a).unwrap();
        assert_eq!(catalog.left().unwrap(), (3, 0));
    }

    #[test]
    fn a_changed_picture_is_read_anew() {
        let folder = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open(folder.path()).unwrap();
        catalog.update(&[new("a.png", 1)], &[]).unwrap();
        let before = catalog.entries().unwrap().remove(0);
        let id = before.id;
        catalog.keep_reading(&before, &reading("secret")).unwrap();
        // As the editor's blur leaves it: what was read before must be gone too.
        let changed = New { app: String::new(), title: String::new(), ..new("a.png", 2) };
        catalog.update(&[changed], &[]).unwrap();
        catalog.keep_reading(&before, &reading("secret")).unwrap();
        let entry = &catalog.entries().unwrap()[0];
        assert_eq!((entry.id, entry.state, entry.app.as_str()), (id, State::Waiting, "Notes"));
        assert_eq!(catalog.reading(id).unwrap(), None);
        catalog.texts(|_, text, _| assert_eq!(text, "")).unwrap();
    }
}
