//! Save: writes a screenshot where its preset says. It's written under another name first and only then given its own, so
//! nobody ever sees half of one, and it never takes the place of a file that's there. When its folder is gone or the disk
//! is full it goes to a safe folder instead.

// ── Imports ───────────────────────────────
use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

use crate::Picture;
use crate::names::{self, Shot};
use crate::settings::Preset;

// ── Constants ─────────────────────────────
/// The ending of a file that isn't whole yet.
pub const PART: &str = "broshot-part";
/// Where a screenshot's app and title are kept beside its pixels, for a library that's read again from the files: a
/// named stream, which only NTFS has and which stays behind when the file is sent to someone.
const NOTE: &str = ":broshot";
/// How many names are tried: `shot`, `shot (2)`…
const COPIES: u32 = 10_000;

// ── Types ─────────────────────────────────
/// Where a screenshot ended up.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub path: PathBuf,
    /// Why it's in the safe folder; none when it's where it belongs.
    pub moved: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub app: String,
    pub title: String,
}

// ── Private helpers ───────────────────────
fn with(path: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(ending);
    name.into()
}

/// Gives a file its name unless that's taken, which `fs::rename` would write over.
#[cfg(windows)]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    // Past 247 characters Windows only takes a path in this form, which has no `/` or `..`.
    let wide = |path: &Path| -> io::Result<Vec<u16>> {
        let path = std::path::absolute(path)?;
        let text = path.as_os_str();
        let long = text.encode_wide().count() > 247 && !text.to_string_lossy().starts_with(r"\\");
        let start = if long { r"\\?\" } else { "" };
        Ok(start.encode_utf16().chain(text.encode_wide()).chain([0]).collect())
    };
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both end in a zero and outlive the call.
    let done = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) };
    if done == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

#[cfg(not(windows))]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to).and_then(|()| fs::remove_file(from))
}

/// Writes `bytes` to a new file at `stem` with `extension`, numbered when that name is taken.
fn write_new(stem: &Path, extension: &str, bytes: &[u8], note: &Note) -> io::Result<PathBuf> {
    static RUNNING: AtomicU32 = AtomicU32::new(0);
    if let Some(folder) = stem.parent() {
        fs::create_dir_all(folder)?;
    }
    let one = format!("{}-{}", std::process::id(), RUNNING.fetch_add(1, Ordering::Relaxed));
    let part = stem.with_file_name(format!("{one}.{PART}"));
    let written = (|| {
        let mut file = fs::File::create_new(&part)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if *note != Note::default() {
            // The library works without it, and not every disk has such streams.
            let _ = serde_json::to_vec(note).map(|text| fs::write(with(&part, NOTE), text));
        }
        for copy in 1..COPIES {
            let number = if copy == 1 { String::new() } else { format!(" ({copy})") };
            let path = with(stem, &format!("{number}.{extension}"));
            match rename_new(&part, &path) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                done => return done.map(|()| path),
            }
        }
        Err(io::Error::new(ErrorKind::AlreadyExists, "too many files have this name"))
    })();
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

fn reason(error: &io::Error, folder: &Path) -> String {
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "The disk is full.".into(),
        ErrorKind::PermissionDenied => format!("Broshot may not write to {}.", folder.display()),
        ErrorKind::NotFound if folder.as_os_str().is_empty() => "There's no folder to save in yet.".into(),
        ErrorKind::NotFound => format!("{} isn't there.", folder.display()),
        _ => format!("{} can't be written to: {error}.", folder.display()),
    }
}

// ── Public API ────────────────────────────
/// Saves a screenshot by its preset, or into `safe` when that can't be done. An error means it's in neither: the caller
/// still has the picture and says so.
pub fn save(picture: &Picture, preset: &Preset, shot: &Shot, safe: &Path) -> Result<Saved, String> {
    save_bytes(&picture.encode(preset.format, preset.quality)?, preset, shot, safe)
}

/// `save` for a picture that's already in its preset's format.
pub fn save_bytes(bytes: &[u8], preset: &Preset, shot: &Shot, safe: &Path) -> Result<Saved, String> {
    let note = Note { app: shot.app.clone(), title: shot.title.clone() };
    let extension = preset.format.extension();
    // The preset's own folder is never made here: a drive that's missing would leave screenshots where nobody looks.
    let there = if preset.folder.is_dir() { Ok(()) } else { Err(io::Error::from(ErrorKind::NotFound)) };
    let stem = names::path(&preset.pattern, &preset.folder, shot, &preset.name);
    let why = match there.and_then(|()| write_new(&stem, extension, bytes, &note)) {
        Ok(path) => return Ok(Saved { path, moved: None }),
        Err(error) => reason(&error, &preset.folder),
    };
    let stem = names::path("{app}_{date}_{time}", safe, shot, &preset.name);
    match write_new(&stem, extension, bytes, &note) {
        Ok(path) => Ok(Saved { path, moved: Some(why) }),
        Err(error) => Err(format!("{why} The safe folder failed too: {}", reason(&error, safe))),
    }
}

/// Writes an edited picture beside the original, or over it: then the original is only gone once the new one is whole.
pub fn save_edited(picture: &Picture, original: &Path, quality: u8, replace: bool) -> Result<PathBuf, String> {
    let format = crate::picture::Format::of(original).unwrap_or_default();
    let bytes = picture.encode(format, quality)?;
    let folder = original.parent().unwrap_or(original);
    let failed = |error: io::Error| reason(&error, folder);
    let note = note(original).unwrap_or_default();
    let stem = original.with_extension("");
    if !replace {
        return write_new(&with(&stem, " edited"), format.extension(), &bytes, &note).map_err(failed);
    }
    let whole = write_new(&with(&stem, " new"), PART, &bytes, &note).map_err(failed)?;
    match fs::rename(&whole, original) {
        Ok(()) => Ok(original.into()),
        Err(error) => {
            let _ = fs::remove_file(&whole);
            Err(failed(error))
        }
    }
}

/// The app and title a screenshot was taken of, when its file still knows them.
pub fn note(path: &Path) -> Option<Note> {
    serde_json::from_slice(&fs::read(with(path, NOTE)).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::Format;

    fn preset(folder: &Path) -> Preset {
        Preset { folder: folder.into(), pattern: "{year}/{app}".into(), ..Preset::default() }
    }

    fn shot() -> Shot {
        Shot { app: "Notes".into(), title: "List".into(), ..Shot::default() }
    }

    fn files(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> =
            fs::read_dir(folder).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        let folder = tempfile::tempdir().unwrap();
        let picture = Picture::filled(4, 4, [1, 2, 3, 255]);
        let mut paths = Vec::new();
        for _ in 0..3 {
            let saved = save(&picture, &preset(folder.path()), &shot(), folder.path()).unwrap();
            assert_eq!(saved.moved, None);
            paths.push(saved.path);
        }
        let inside = paths[0].parent().unwrap();
        assert_eq!(files(inside), ["Notes (2).png", "Notes (3).png", "Notes.png"], "and no part is left");
        assert!(paths.iter().all(|path| Picture::read(path).unwrap() == picture));
        #[cfg(windows)]
        assert_eq!(note(&paths[2]), Some(Note { app: "Notes".into(), title: "List".into() }));
    }

    #[test]
    fn many_at_once_never_take_each_others_place() {
        let folder = tempfile::tempdir().unwrap();
        let shades: Vec<u8> = (0..24).collect();
        std::thread::scope(|scope| {
            for shade in &shades {
                scope.spawn(|| {
                    let picture = Picture::filled(4, 4, [*shade, 0, 0, 255]);
                    save(&picture, &preset(folder.path()), &shot(), folder.path()).unwrap()
                });
            }
        });
        let inside = fs::read_dir(folder.path()).unwrap().next().unwrap().unwrap().path();
        let mut kept: Vec<u8> =
            files(&inside).iter().map(|name| Picture::read(&inside.join(name)).unwrap().rgba[0]).collect();
        kept.sort_unstable();
        assert_eq!(kept, shades);
    }

    #[test]
    fn a_missing_folder_sends_it_to_the_safe_one() {
        let (folder, safe) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let gone = folder.path().join("unplugged");
        let picture = Picture::filled(4, 4, [9, 9, 9, 255]);
        let saved = save(&picture, &preset(&gone), &shot(), &safe.path().join("Rescued")).unwrap();
        assert!(saved.path.starts_with(safe.path()) && saved.path.is_file());
        assert!(saved.moved.unwrap().ends_with("unplugged isn't there."));
        assert!(!gone.exists(), "it isn't made up again somewhere else");
        // A file where the safe folder should be: neither works, and the caller hears it.
        fs::write(safe.path().join("file"), "x").unwrap();
        assert!(save(&picture, &preset(&gone), &shot(), &safe.path().join("file")).is_err());
    }

    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        let folder = tempfile::tempdir().unwrap();
        // A folder can't be made where a file is.
        fs::write(folder.path().join("2026"), "x").unwrap();
        let blocked = Preset { pattern: "2026/{app}".into(), ..preset(folder.path()) };
        let safe = folder.path().join("safe");
        let saved = save(&Picture::filled(4, 4, [0; 4]), &blocked, &shot(), &safe).unwrap();
        assert!(saved.moved.is_some());
        assert_eq!(files(folder.path()), ["2026", "safe"]);
        assert_eq!(files(&safe).len(), 1);
    }

    #[test]
    fn an_edited_copy_goes_beside_the_original_unless_it_replaces_it() {
        let folder = tempfile::tempdir().unwrap();
        let (old, new) = (Picture::filled(4, 4, [0, 0, 0, 255]), Picture::filled(2, 2, [255, 0, 0, 255]));
        let jpg = Preset { format: Format::Jpg, pattern: "a.b".into(), ..preset(folder.path()) };
        let original = save(&old, &jpg, &shot(), folder.path()).unwrap().path;
        let copy = save_edited(&new, &original, 90, false).unwrap();
        assert_eq!(copy.file_name().unwrap(), "a.b edited.jpg");
        assert_eq!(Picture::size_of(&original), Some((4, 4)));
        assert_eq!(save_edited(&new, &original, 90, true).unwrap(), original);
        assert_eq!(Picture::size_of(&original), Some((2, 2)));
        assert_eq!(files(folder.path()), ["a.b edited.jpg", "a.b.jpg"]);
    }
}
