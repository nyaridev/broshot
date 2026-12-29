//! Names: turns a pattern such as `{year}/{month}/{app}_{time}` into the subfolders and the name of a screenshot, all of it
//! allowed on Windows.

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};

// ── Constants ─────────────────────────────
/// What a pattern can hold, with what it stands for.
pub const TOKENS: [(&str, &str); 13] = [
    ("year", "2026"),
    ("month", "12"),
    ("day", "28"),
    ("hour", "14"),
    ("minute", "30"),
    ("second", "05"),
    ("date", "2026-12-28"),
    ("time", "14-30-05"),
    ("app", "The app's name"),
    ("title", "The window's title"),
    ("width", "In pixels"),
    ("height", "In pixels"),
    ("preset", "The name at the top"),
];
/// The pattern a new preset has.
pub const DEFAULT: &str = "{year}/{month}/{app}_{date}_{time}";
/// Subfolders and names to pick from. One of each, put together, is a pattern.
pub const READY_FOLDERS: [&str; 4] = ["", "{year}/", "{year}/{month}/", "{year}/{month}/{day}/"];
pub const READY_NAMES: [&str; 3] = ["{app}_{date}_{time}", "{date}_{time}", "{title}"];
/// The longest folder or file name, in UTF-16 units as Windows counts. It allows 255; this leaves room to number copies.
const LONGEST_NAME: usize = 120;
/// The longest whole path: past 259 many programs can't open a file.
const LONGEST_PATH: usize = 245;
/// The shortest a name is cut to when its folder's path is long already.
const SHORTEST_NAME: usize = 16;
/// Names Windows keeps for devices, whatever comes after a dot.
const DEVICES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

// ── Types ─────────────────────────────────
/// What's known of a screenshot as it's taken.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shot {
    pub taken: DateTime<Local>,
    /// The app and the title of the window it shows; empty for a whole screen.
    pub app: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
}

// ── Private helpers ───────────────────────
fn value(token: &str, shot: &Shot, preset: &str) -> Option<String> {
    let time = |format: &str| Some(shot.taken.format(format).to_string());
    match token {
        "year" => time("%Y"),
        "month" => time("%m"),
        "day" => time("%d"),
        "hour" => time("%H"),
        "minute" => time("%M"),
        "second" => time("%S"),
        "date" => time("%Y-%m-%d"),
        "time" => time("%H-%M-%S"),
        "app" => Some(if shot.app.trim().is_empty() { "Screen".into() } else { shot.app.clone() }),
        "title" => Some(if shot.title.trim().is_empty() { "Screen".into() } else { shot.title.clone() }),
        "width" => Some(shot.width.to_string()),
        "height" => Some(shot.height.to_string()),
        "preset" => Some(preset.into()),
        _ => None,
    }
}

fn long(name: &str) -> usize {
    name.encode_utf16().count()
}

/// The start of `name` that's at most `most` UTF-16 units long.
fn cut(name: &str, most: usize) -> &str {
    let mut units = 0;
    let end = name.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > most
    });
    end.map_or(name, |(at, _)| &name[..at])
}

/// `name` as Windows takes it, for a folder or a file without its ending; empty when nothing of it is left.
fn allowed(name: &str) -> String {
    let swapped = name.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '-' } else { c });
    let swapped: String = swapped.collect();
    // Windows drops dots and spaces at the end, and then can't find the file.
    let trimmed = cut(swapped.trim_start(), LONGEST_NAME).trim_end_matches([' ', '.']);
    let device = trimmed.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    if DEVICES.contains(&device.as_str()) { format!("_{trimmed}") } else { trimmed.into() }
}

/// Splits a pattern into plain text and the names between braces, in order.
fn pieces(pattern: &str) -> Vec<Result<&str, &str>> {
    let (mut pieces, mut rest) = (Vec::new(), pattern);
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|at| open + at) else { break };
        pieces.push(Ok(&rest[..open]));
        pieces.push(Err(&rest[open + 1..close]));
        rest = &rest[close + 1..];
    }
    pieces.push(Ok(rest));
    pieces
}

// ── Public API ────────────────────────────
/// The ready subfolders a pattern begins with; none when it has others.
pub fn ready_folders(pattern: &str) -> Option<&'static str> {
    let folders = &pattern[..pattern.rfind(['/', '\\']).map_or(0, |at| at + 1)];
    READY_FOLDERS.into_iter().find(|ready| *ready == folders)
}

/// The ready subfolders and name a pattern is made of; none when it's one of the user's own.
pub fn ready(pattern: &str) -> Option<(&'static str, &'static str)> {
    let folders = ready_folders(pattern)?;
    let name = READY_NAMES.into_iter().find(|ready| *ready == &pattern[folders.len()..])?;
    Some((folders, name))
}

/// What's wrong with a pattern, in words; none when nothing is.
pub fn problem(pattern: &str) -> Option<String> {
    let known = |name: &str| TOKENS.iter().any(|(token, _)| *token == name);
    let unknown = pieces(pattern).into_iter().find_map(|piece| piece.err().filter(|name| !known(name)));
    if let Some(name) = unknown {
        return Some(format!("{{{name}}} isn't one of the fields."));
    }
    pattern.trim().is_empty().then(|| "Write a name, or add a field.".into())
}

/// The path of a screenshot without its ending, inside `folder`: its subfolders and name by `pattern`. Never empty, never
/// outside `folder`, and never too long for Windows.
pub fn path(pattern: &str, folder: &Path, shot: &Shot, preset: &str) -> PathBuf {
    // Only the pattern makes subfolders: a slash in a window's title is part of a name.
    let mut parts = vec![String::new()];
    for piece in pieces(pattern) {
        match piece {
            Ok(text) => {
                let mut texts = text.split(['/', '\\']);
                parts.last_mut().expect("one at least").push_str(texts.next().unwrap_or_default());
                parts.extend(texts.map(Into::into));
            }
            Err(token) => {
                let value = value(token, shot, preset).unwrap_or_else(|| format!("{{{token}}}"));
                parts.last_mut().expect("one at least").push_str(&value.replace(['/', '\\'], "-"));
            }
        }
    }
    let name = allowed(&parts.pop().expect("one at least"));
    let name = if name.is_empty() { shot.taken.format("%Y-%m-%d_%H-%M-%S").to_string() } else { name };
    let mut path = folder.to_path_buf();
    // Leaves room for the shortest name, dropping the deepest subfolders when there's none.
    for part in parts.iter().map(|part| allowed(part)).filter(|part| !part.is_empty()) {
        if long(&path.to_string_lossy()) + long(&part) + SHORTEST_NAME + 2 <= LONGEST_PATH {
            path.push(part);
        }
    }
    let room = LONGEST_PATH.saturating_sub(long(&path.to_string_lossy()) + 1).max(SHORTEST_NAME);
    let name = cut(&name, room).trim_end_matches([' ', '.']);
    path.join(name)
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn shot() -> Shot {
        Shot {
            taken: Local.with_ymd_and_hms(2026, 1, 7, 9, 5, 3).unwrap(),
            app: "Visual Studio Code".into(),
            title: "main.rs — broshot: a/b".into(),
            width: 800,
            height: 600,
        }
    }

    fn made(pattern: &str) -> String {
        let path = path(pattern, Path::new("C:/shots"), &shot(), "Work");
        path.strip_prefix("C:/shots").unwrap().to_string_lossy().replace('\\', "/")
    }

    #[test]
    fn a_pattern_makes_subfolders_and_a_name() {
        assert_eq!(made("{year}/{month}/{day}/{app}_{time}"), "2026/01/07/Visual Studio Code_09-05-03");
        assert_eq!(made("{preset}\\{date} {width}x{height}"), "Work/2026-01-07 800x600");
    }

    #[test]
    fn what_windows_forbids_never_reaches_a_name() {
        assert_eq!(made("{title}"), "main.rs — broshot- a-b", "a title's slash makes no folder");
        assert_eq!(made("a<b>|c?/d*. . "), "a-b--c-/d-");
        assert_eq!(made("nul/con.txt"), "_nul/_con.txt");
        assert_eq!(made("../../{year}"), "2026", "it can't leave its folder");
        assert_eq!(made("C:/x"), "C-/x");
        for empty in ["", " ", "a/", "..."] {
            assert!(made(empty).ends_with("2026-01-07_09-05-03"), "{empty:?}");
        }
    }

    #[test]
    fn a_long_title_is_cut_to_what_opens_everywhere() {
        let long_shot = Shot { title: "🦊ż".repeat(300), ..shot() };
        let deep = PathBuf::from(format!("C:/{}", "deep/".repeat(40)));
        for folder in [Path::new("C:/shots"), &deep] {
            let path = path("{title}/{title}/{title}", folder, &long_shot, "");
            assert!(path.starts_with(folder));
            assert!(long(&path.to_string_lossy()) <= LONGEST_PATH, "{}", long(&path.to_string_lossy()));
            assert!(path.file_name().is_some_and(|name| !name.is_empty()));
        }
    }

    #[test]
    fn a_pattern_is_a_ready_one_only_when_all_of_it_is() {
        assert_eq!(ready(DEFAULT), Some(("{year}/{month}/", "{app}_{date}_{time}")));
        for folders in READY_FOLDERS {
            for name in READY_NAMES {
                let pattern = format!("{folders}{name}");
                assert_eq!(ready(&pattern), Some((folders, name)));
                assert_eq!(problem(&pattern), None);
            }
        }
        for own in [
            "",
            " {title}",
            "{title} ",
            "{month}/{title}",
            "{year}\\{title}",
            "{year}/{app}",
            "{date}/{title}",
            "/{title}",
        ] {
            assert_eq!(ready(own), None, "{own:?}");
        }
        assert_eq!(ready_folders("{year}/{width}"), Some("{year}/"));
        assert_eq!(ready_folders("{app}/{title}"), None);
    }

    #[test]
    fn an_unknown_field_is_named() {
        assert_eq!(problem("{year}/{moon}"), Some("{moon} isn't one of the fields.".into()));
        assert_eq!(problem(DEFAULT), None);
        assert!(problem("  ").is_some());
        assert_eq!(made("{moon} {year"), "{moon} {year");
        let shot = shot();
        assert!(TOKENS.iter().all(|(token, _)| value(token, &shot, "").is_some()));
    }
}
