//! Library: every screenshot in the chosen folders. A look at the disk brings the catalog in line with the files; what the
//! window shows and searches is kept in memory, so typing in the search never waits for either.

// ── Imports ───────────────────────────────
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Local};

use crate::catalog::{Catalog, Entry, Found, New, State};
use crate::mirage::{self, Engine, Go, Reading};
use crate::names::Shot;
use crate::picture::Format;
use crate::search::{Index, Match};
use crate::tags::{self, Rule};
use crate::{Picture, save};

// ── Types ─────────────────────────────────
/// What the user looks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub search: String,
    pub app: Option<String>,
    pub tag: Option<String>,
    /// Taken at this time or later, unix seconds.
    pub since: Option<i64>,
    pub oldest_first: bool,
}

/// The screenshots as they were at the last look, ready to be searched.
#[derive(Default)]
pub struct Library {
    /// The newest first.
    pub entries: Vec<Entry>,
    index: Index,
    /// The apps and the tags there are, with how many screenshots have each; the most used first.
    pub apps: Vec<(String, usize)>,
    pub tags: Vec<(String, usize)>,
}

// ── Private helpers ───────────────────────
fn millis(file: &fs::Metadata) -> i64 {
    let since = file.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn found(path: PathBuf) -> Option<Found> {
    let about = fs::metadata(&path).ok()?;
    Some(Found { path, bytes: about.len(), modified: millis(&about) })
}

/// The screenshots right in `folder`, and the folders in it.
fn list(folder: &Path, files: &mut Vec<Found>, folders: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for item in fs::read_dir(folder)? {
        let item = item?;
        // Windows gives these along with the name, so a file isn't opened for them. A link isn't followed: it could lead
        // back up.
        let kind = item.file_type()?;
        if kind.is_dir() {
            folders.push(item.path());
        } else if kind.is_file()
            && Format::of(Path::new(&item.file_name())).is_some()
            && let Ok(about) = item.metadata()
        {
            files.push(Found { path: item.path(), bytes: about.len(), modified: millis(&about) });
        }
    }
    Ok(())
}

/// Every screenshot in `folder` and the folders in it. Those that can't be read go in `closed`: what's in them isn't gone.
fn walk(folder: PathBuf, files: &mut Vec<Found>, closed: &mut Vec<PathBuf>) {
    let mut folders = vec![folder];
    while let Some(folder) = folders.pop() {
        if list(&folder, files, &mut folders).is_err() {
            closed.push(folder);
        }
    }
}

/// What a file says of itself; none when it isn't a picture.
fn look_at(found: &Found, waiting: bool) -> Option<New> {
    let size = Picture::size_of(&found.path)?;
    let note = save::note(&found.path).unwrap_or_default();
    let taken = found.modified / 1000;
    Some(New { found: found.clone(), taken, size, app: note.app, title: note.title, waiting })
}

/// A file that changed since `entry` was made: it was taken when it was, and is read again when it had been.
fn changed(found: &Found, entry: &Entry) -> Option<New> {
    look_at(found, entry.state != State::Unread).map(|new| New { taken: entry.taken, ..new })
}

fn counted<'a>(names: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    names.filter(|name| !name.is_empty()).for_each(|name| *counts.entry(name).or_default() += 1);
    let mut counts: Vec<_> = counts.into_iter().map(|(name, count)| (name.to_string(), count)).collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    counts
}

/// The day a screenshot was taken, as it's typed in a search.
fn day(entry: &Entry) -> String {
    let taken = DateTime::from_timestamp(entry.taken, 0).unwrap_or_default().with_timezone(&Local);
    taken.format("%Y-%m-%d %B").to_string()
}

fn tag_by_itself(catalog: &mut Catalog, entry: &Entry, rules: &[Rule]) -> Result<(), String> {
    let reading = catalog.reading(entry.id)?;
    catalog.set_automatic(entry.id, &tags::automatic(&entry.app, &entry.title, reading.as_ref(), rules))
}

// ── Public API ────────────────────────────
/// Brings the catalog in line with the files in `folders`; says whether anything changed. Files Broshot didn't take are
/// shown and not read: a folder can hold years of pictures.
pub fn scan(catalog: &mut Catalog, folders: &[PathBuf], rules: &[Rule]) -> Result<bool, String> {
    let known = catalog.known()?;
    // An unplugged drive or a folder that's locked: what was known of it is kept as it is.
    let (mut files, mut closed) = (Vec::new(), Vec::new());
    for folder in folders.iter().filter_map(|folder| std::path::absolute(folder).ok()) {
        walk(folder, &mut files, &mut closed);
    }
    let there: HashSet<&Path> = files.iter().map(|file| file.path.as_path()).collect();
    let mut gone: Vec<&Found> = Vec::new();
    for (path, (found, present)) in &known {
        // Out of every chosen folder counts as gone too.
        if *present && !there.contains(path.as_path()) && !closed.iter().any(|folder| path.starts_with(folder)) {
            gone.push(found);
        }
    }
    let (mut new, mut back) = (Vec::new(), Vec::new());
    for file in &files {
        match known.get(&file.path) {
            Some((before, present)) if before.bytes == file.bytes && before.modified == file.modified => {
                if !present {
                    back.push(file.path.clone());
                }
            }
            // It changed in another program.
            Some(_) => new.extend(catalog.entry(&file.path)?.and_then(|entry| changed(file, &entry))),
            None => {
                let same = |old: &&Found| old.bytes == file.bytes && old.modified == file.modified;
                let Some(at) = gone.iter().position(same) else {
                    new.extend(look_at(file, false));
                    continue;
                };
                catalog.moved(&gone.swap_remove(at).path, &file.path)?;
                back.push(file.path.clone());
            }
        }
    }
    let gone: Vec<PathBuf> = gone.into_iter().map(|found| found.path.clone()).collect();
    catalog.update(&new, &gone)?;
    catalog.back(&back)?;
    for one in &new {
        if let Some(entry) = catalog.entry(&one.found.path)? {
            tag_by_itself(catalog, &entry, rules)?;
        }
    }
    Ok(!(new.is_empty() && gone.is_empty() && back.is_empty()))
}

/// Adds a screenshot that was just saved, or one that was edited, with what's known of it.
pub fn add(catalog: &mut Catalog, path: &Path, shot: &Shot, waiting: bool, rules: &[Rule]) -> Result<Entry, String> {
    let path = std::path::absolute(path).map_err(|error| error.to_string())?;
    let found = found(path.clone()).ok_or("The screenshot isn't there any more.")?;
    let size = (shot.width, shot.height);
    let (app, title) = (shot.app.clone(), shot.title.clone());
    let new = New { found, taken: shot.taken.timestamp(), size, app, title, waiting };
    catalog.update(&[new], &[])?;
    let entry = catalog.entry(&path)?.ok_or("The library didn't take the screenshot.")?;
    tag_by_itself(catalog, &entry, rules)?;
    Ok(entry)
}

/// Reads the next screenshot that waits for Mirage, `first` before the others. Gives its id; none when nothing waits or
/// `go_on`, which is asked about that one, said to stop. `so_far` hears of which one it reads what, from the start on; only
/// all of it is kept.
pub fn read_next<E: Engine + Send>(
    catalog: &mut Catalog,
    engines: &mut [E],
    rules: &[Rule],
    first: Option<i64>,
    mut go_on: impl FnMut(i64) -> Go,
    mut so_far: impl FnMut(i64, &Reading),
) -> Result<Option<i64>, String> {
    let Some(entry) = catalog.next_waiting(first)? else { return Ok(None) };
    // The file may have changed or gone since the last look at the folders. What's read of it now would be thrown away, and
    // it would wait forever.
    match found(entry.path.clone()) {
        None if entry.path.parent().is_some_and(Path::is_dir) => {
            catalog.update(&[], &[entry.path])?;
            return Ok(Some(entry.id));
        }
        Some(now) if (now.bytes, now.modified) != (entry.bytes, entry.modified) => {
            match changed(&now, &entry) {
                Some(new) => catalog.update(&[new], &[])?,
                None => catalog.failed(entry.id)?,
            }
            return Ok(Some(entry.id));
        }
        _ => {}
    }
    so_far(entry.id, &Reading::default());
    let so_far = |reading: &Reading| so_far(entry.id, reading);
    let read =
        Picture::read(&entry.path).and_then(|picture| mirage::read(&picture, engines, || go_on(entry.id), so_far));
    match read {
        Ok(None) => return Ok(None),
        Ok(Some(reading)) => {
            catalog.keep_reading(&entry, &reading)?;
            tag_by_itself(catalog, &entry, rules)?;
        }
        Err(why) => {
            eprintln!("broshot: Mirage couldn't read {}: {why}", entry.path.display());
            catalog.failed(entry.id)?;
        }
    }
    Ok(Some(entry.id))
}

/// Gives every screenshot its automatic tags again, for rules that changed.
pub fn tag_again(catalog: &mut Catalog, rules: &[Rule]) -> Result<(), String> {
    for entry in catalog.entries()? {
        tag_by_itself(catalog, &entry, rules)?;
    }
    Ok(())
}

impl Library {
    pub fn load(catalog: &Catalog) -> Result<Library, String> {
        Library::new(catalog.entries()?, |each| catalog.texts(each))
    }

    /// From `entries`, the newest first; `texts` hands each one's id with its text and its objects over.
    pub fn new(
        entries: Vec<Entry>,
        texts: impl FnOnce(&mut dyn FnMut(i64, &str, &str)) -> Result<(), String>,
    ) -> Result<Library, String> {
        let mut index = Index::default();
        let places: HashMap<i64, u32> = entries.iter().enumerate().map(|(at, entry)| (entry.id, at as u32)).collect();
        for (at, entry) in entries.iter().enumerate() {
            let name = entry.path.file_stem().unwrap_or_default().to_string_lossy();
            let about = [&*name, &entry.app, &entry.title, &entry.description, &day(entry)].join("\n");
            index.add(at as u32, &about);
            entry.tags.iter().for_each(|tag| index.add(at as u32, tag));
        }
        texts(&mut |id, text, objects| {
            if let Some(at) = places.get(&id) {
                index.add(*at, text);
                index.add(*at, objects);
            }
        })?;
        let apps = counted(entries.iter().map(|entry| entry.app.as_str()));
        let tags = counted(entries.iter().flat_map(|entry| entry.tags.iter().map(String::as_str)));
        Ok(Library { entries, index, apps, tags })
    }

    /// The places of the entries that fit `query`: those with all its words first, then those with words that are only
    /// close. The second number says how many the first are.
    pub fn find(&self, query: &Query) -> (Vec<u32>, usize) {
        let words = (!query.search.trim().is_empty()).then(|| self.index.find(&query.search));
        let fits = |at: &u32| {
            let entry = &self.entries[*at as usize];
            query.app.as_ref().is_none_or(|app| entry.app == *app)
                && query.tag.as_ref().is_none_or(|tag| entry.tags.contains(tag))
                && query.since.is_none_or(|since| entry.taken >= since)
                && words.as_ref().is_none_or(|words| words.contains_key(at))
        };
        let mut places: Vec<u32> = (0..self.entries.len() as u32).filter(fits).collect();
        if query.oldest_first {
            places.reverse();
        }
        let Some(words) = words else { return (places.clone(), places.len()) };
        places.sort_by_key(|at| words[at]);
        let exact = places.partition_point(|at| words[at] == Match::Exact);
        (places, exact)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use chrono::TimeZone;

    use super::*;
    use crate::settings::Preset;

    struct Home {
        folder: tempfile::TempDir,
        catalog: Catalog,
    }

    impl Home {
        fn new() -> Home {
            let folder = tempfile::tempdir().unwrap();
            fs::create_dir(folder.path().join("shots")).unwrap();
            let catalog = Catalog::open(&folder.path().join("data")).unwrap();
            Home { folder, catalog }
        }

        fn shots(&self) -> PathBuf {
            self.folder.path().join("shots")
        }

        /// Saves a screenshot of its own size, so no two files are the same.
        fn take(&self, app: &str, side: u32) -> PathBuf {
            let preset = Preset { folder: self.shots(), pattern: "{app}/{app}".into(), ..Preset::default() };
            let picture = Picture::filled(side, 9, [side as u8, 1, 2, 255]);
            let shot = Shot { app: app.into(), title: format!("About {app}"), ..Shot::default() };
            save::save(&picture, &preset, &shot, self.folder.path()).unwrap().path
        }

        fn scan(&mut self) -> bool {
            let folders = [self.shots()];
            scan(&mut self.catalog, &folders, &[]).unwrap()
        }

        fn apps(&self) -> Vec<String> {
            let mut apps: Vec<_> = self.catalog.entries().unwrap().into_iter().map(|entry| entry.app).collect();
            apps.sort();
            apps
        }
    }

    /// Reads "Hello" on everything, or fails.
    struct Hello(bool);

    impl Engine for Hello {
        fn describe(&mut self, _: &[u8], _: u32, _: u32, _: &str) -> Result<String, String> {
            let said = r#"{"text":[{"string":"Hello faktura","bbox":[0,0,900,900],"score":0.9}]}"#;
            if self.0 { Ok(said.into()) } else { Err("It crashed.".into()) }
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_library_is_read_again_from_its_files() {
        let mut home = Home::new();
        home.take("Firefox", 10);
        home.take("Notes", 11);
        fs::write(home.shots().join("broken.png"), "no picture").unwrap();
        fs::write(home.shots().join("readme.txt"), "no picture").unwrap();
        assert!(home.scan());
        assert_eq!(home.apps(), ["Firefox", "Notes"], "the files know their app");
        let entry = &home.catalog.entries().unwrap()[0];
        assert_eq!((entry.tags.len(), entry.state, entry.height), (1, State::Unread, 9));
    }

    #[test]
    fn a_second_look_changes_nothing_and_a_moved_file_keeps_its_tags() {
        let mut home = Home::new();
        let path = home.take("Notes", 10);
        home.scan();
        assert!(!home.scan());
        let id = home.catalog.entries().unwrap()[0].id;
        home.catalog.add_tag(id, "mine").unwrap();
        fs::rename(&path, home.shots().join("elsewhere.png")).unwrap();
        assert!(home.scan());
        let entries = home.catalog.entries().unwrap();
        assert_eq!((entries.len(), entries[0].id), (1, id));
        assert!(entries[0].path.ends_with("elsewhere.png") && entries[0].tags.contains(&"mine".to_string()));
        assert!(!home.scan());
    }

    #[test]
    fn deleted_files_go_and_an_unplugged_folder_stays() {
        let mut home = Home::new();
        let path = home.take("Notes", 10);
        home.take("Mail", 11);
        home.scan();
        fs::remove_file(path).unwrap();
        assert!(home.scan());
        assert_eq!(home.catalog.entries().unwrap().len(), 1);
        let away = home.folder.path().join("away");
        fs::rename(home.shots(), &away).unwrap();
        assert!(!home.scan(), "the folder isn't there, so nothing is known of its files");
        assert_eq!(home.catalog.entries().unwrap().len(), 1);
        fs::rename(&away, home.shots()).unwrap();
        assert!(!home.scan());
        assert!(scan(&mut home.catalog, &[], &[]).unwrap(), "it isn't one of the folders any more");
        assert!(home.catalog.entries().unwrap().is_empty());
    }

    #[test]
    fn mirage_reads_what_was_taken_and_its_rules_apply() {
        let mut home = Home::new();
        // One color all over would have nothing to read.
        let path = home.shots().join("one.png");
        let mut picture = Picture::filled(20, 20, [9, 9, 9, 255]);
        picture.rgba[0] = 200;
        fs::write(&path, picture.encode(Format::Png, 90).unwrap()).unwrap();
        let shot = Shot { app: "Mail".into(), width: 20, height: 20, ..Shot::default() };
        let rules = [Rule { find: "faktura".into(), tag: "invoice".into() }];
        add(&mut home.catalog, &path, &shot, true, &rules).unwrap();
        assert_eq!(home.catalog.entries().unwrap()[0].tags, ["mail"], "known before it's read");
        assert_eq!(read_next(&mut home.catalog, &mut [Hello(true)], &rules, None, |_| Go::Stop, |_, _| {}), Ok(None));
        assert!(
            read_next(&mut home.catalog, &mut [Hello(false)], &rules, None, |_| Go::Calmly, |_, _| {})
                .unwrap()
                .is_some()
        );
        assert!(
            read_next(&mut home.catalog, &mut [Hello(true)], &rules, None, |_| Go::Calmly, |_, _| {})
                .unwrap()
                .is_some()
        );
        assert_eq!(read_next(&mut home.catalog, &mut [Hello(true)], &rules, None, |_| Go::Calmly, |_, _| {}), Ok(None));
        assert_eq!(home.catalog.entries().unwrap()[0].tags, ["invoice", "mail"]);
        tag_again(&mut home.catalog, &[]).unwrap();
        assert_eq!(home.catalog.entries().unwrap()[0].tags, ["mail"]);
        assert!(!home.scan(), "a look at the disk finds it as it was saved");
        let library = Library::load(&home.catalog).unwrap();
        assert_eq!(library.find(&Query { search: "hallo fakturą".into(), ..Query::default() }), (vec![0], 0));
        assert_eq!(library.find(&Query { search: "hello".into(), ..Query::default() }), (vec![0], 1));
    }

    #[test]
    fn half_a_reading_is_told_and_never_kept() {
        let mut home = Home::new();
        let path = home.shots().join("wide.png");
        // Two pieces, with something in each.
        let mut picture = Picture::filled(1600, 300, [250; 4]);
        (picture.rgba[400], picture.rgba[1500 * 4]) = (0, 0);
        fs::write(&path, picture.encode(Format::Png, 90).unwrap()).unwrap();
        add(&mut home.catalog, &path, &Shot::default(), true, &[]).unwrap();
        // It stops after the first piece: asked to, then because the engine crashed.
        for crashes in [false, true] {
            let (mut asked, mut told) = (0, Vec::new());
            let go_on = |_| {
                asked += 1;
                if crashes || asked < 3 { Go::Calmly } else { Go::Stop }
            };
            let mut engine = [Stops { after: if crashes { 2 } else { 9 } }];
            let done = read_next(&mut home.catalog, &mut engine, &[], None, go_on, |id, so_far| {
                told.push((id, so_far.clone()))
            });
            let entry = home.catalog.entries().unwrap().remove(0);
            assert_eq!(done, Ok(crashes.then_some(entry.id)));
            assert_eq!(told.iter().map(|(_, so_far)| so_far.lines.len()).collect::<Vec<_>>(), [0, 0, 1]);
            assert_eq!((entry.state, home.catalog.reading(entry.id)), (State::Waiting, Ok(None)));
        }
    }

    /// Says one word of each piece, and crashes after so many looks.
    struct Stops {
        after: usize,
    }

    impl Engine for Stops {
        fn describe(&mut self, _: &[u8], _: u32, _: u32, _: &str) -> Result<String, String> {
            self.after = self.after.checked_sub(1).ok_or("Mirage stopped while it was reading.")?;
            Ok(r#"{"text":[{"string":"Hello","bbox":[10,100,300,200],"score":0.9}]}"#.into())
        }
    }

    #[test]
    fn a_look_at_the_folders_leaves_a_new_screenshot_waiting() {
        let mut home = Home::new();
        let path = home.take("Notes", 10);
        let shot = Shot { app: "Notes".into(), width: 10, height: 9, ..Shot::default() };
        add(&mut home.catalog, &path, &shot, true, &[]).unwrap();
        // The look began before the screenshot was added, so it takes it for new.
        let late = look_at(&found(std::path::absolute(&path).unwrap()).unwrap(), false).unwrap();
        home.catalog.update(&[late], &[]).unwrap();
        let entry = home.catalog.entries().unwrap().remove(0);
        assert_eq!((entry.state, entry.taken), (State::Waiting, shot.taken.timestamp()));
    }

    #[test]
    fn a_file_that_changed_while_it_waited_is_read_as_it_is_and_only_once() {
        let mut home = Home::new();
        let (path, other) = (home.take("Notes", 10), home.take("Mail", 11));
        let shot = Shot { app: "Notes".into(), ..Shot::default() };
        for path in [&path, &other] {
            add(&mut home.catalog, path, &shot, true, &[]).unwrap();
        }
        fs::write(&path, Picture::filled(30, 30, [1, 2, 3, 255]).encode(Format::Png, 90).unwrap()).unwrap();
        fs::remove_file(&other).unwrap();
        let mut rounds = 0;
        while read_next(&mut home.catalog, &mut [Hello(true)], &[], None, |_| Go::Calmly, |_, _| {}).unwrap().is_some()
        {
            rounds += 1;
            assert!(rounds < 10, "it's read over and over");
        }
        let entries = home.catalog.entries().unwrap();
        assert_eq!(entries.len(), 1, "the one that's gone doesn't wait");
        assert_eq!((entries[0].state, entries[0].width), (State::Read, 30));
        assert_eq!(entries[0].taken, shot.taken.timestamp(), "it was taken when it was");
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_folder_hides_nothing_else() {
        let mut home = Home::new();
        let kept = home.take("Notes", 10);
        home.take("Mail", 11);
        home.scan();
        // Listing `Notes` fails as it does for a folder of another user's.
        let (mut files, mut closed) = (Vec::new(), Vec::new());
        walk(home.shots().join("nowhere"), &mut files, &mut closed);
        assert_eq!((files.len(), closed.len()), (0, 1));
        walk(home.shots(), &mut files, &mut closed);
        assert_eq!((files.len(), closed.len()), (2, 1));
        assert!(files.iter().any(|file| file.path == kept));
    }

    fn made_up(count: usize) -> Library {
        let folder = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open(folder.path()).unwrap();
        let start = Local.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap().timestamp();
        let new: Vec<New> = (0..count)
            .map(|i| New {
                found: Found { path: format!("C:/shots/{i}.png").into(), bytes: 1, modified: i as i64 },
                taken: start + i as i64 * 600,
                size: (1920, 1080),
                app: ["Firefox", "Notes", "Mail"][i % 3].into(),
                title: format!("Window {i}"),
                waiting: true,
            })
            .collect();
        catalog.update(&new, &[]).unwrap();
        // About as much text as a page of code, with words of its own.
        let word = |n: usize| -> String {
            let letters = (0..4 + n % 6).map(|at| (b'a' + (n * 31 / (at + 1) % 26) as u8) as char);
            letters.collect::<String>() + &(n % 997).to_string()
        };
        for (i, entry) in catalog.entries().unwrap().iter().enumerate() {
            let text = (0..120).map(|w| word(i * 7 + w * w)).collect::<Vec<_>>().join(" ");
            let line = mirage::Line { text, area: [0.0; 4], score: 1.0 };
            catalog.keep_reading(entry, &mirage::Reading { lines: vec![line], ..Default::default() }).unwrap();
        }
        Library::load(&catalog).unwrap()
    }

    #[test]
    fn filters_narrow_the_list() {
        let library = made_up(9);
        assert_eq!(library.apps, [("Firefox".into(), 3), ("Mail".into(), 3), ("Notes".into(), 3)]);
        let found = |query: Query| library.find(&query).0;
        assert_eq!(found(Query { app: Some("Notes".into()), ..Query::default() }).len(), 3);
        assert_eq!(found(Query { since: Some(library.entries[3].taken), ..Query::default() }), [0, 1, 2, 3]);
        assert_eq!(found(Query { oldest_first: true, ..Query::default() })[0], 8);
        assert_eq!(found(Query { search: "2026-01-01 window notes".into(), ..Query::default() }).len(), 3);
    }

    /// Run it with `cargo test --release -p broshot-core quick -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures"]
    fn how_quick_ten_thousand_are() {
        let library = made_up(10_000);
        for search in ["window", "notes mail", "abcdefgh12", "zażółć"] {
            let start = Instant::now();
            let found = library.find(&Query { search: search.into(), ..Query::default() }).0.len();
            println!("{search}: {found} in {:?}, of {} words", start.elapsed(), library.index.len());
            assert!(start.elapsed() < Duration::from_millis(100));
        }
    }
}
