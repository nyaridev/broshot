//! Settings: what Broshot remembers between runs, saved as `settings.json` in its folder. Each part of the file that's
//! missing or wrong takes its default by itself, so one bad line never costs the rest.

// ── Imports ───────────────────────────────
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::Area;
use crate::names;
use crate::picture::Format;
use crate::tags::Rule;

// ── Constants ─────────────────────────────
const FILE_NAME: &str = "settings.json";
const TEMP_NAME: &str = "settings.json.tmp";
/// Where a file that couldn't be read goes, so saving never destroys it.
const BROKEN_NAME: &str = "settings.broken.json";
/// How often a file that's there but can't be read is tried again, and how long after.
const RETRIES: usize = 10;
const RETRY: Duration = Duration::from_millis(50);
/// The longest wait before a capture, in seconds.
pub const LONGEST_DELAY: u32 = 30;
/// As wide as a pixel is in the magnifier.
pub const WIDEST_GUIDE: u32 = 8;
/// How many hotkeys one capture can have.
pub const MOST_HOTKEYS: usize = 4;

// ── State ─────────────────────────────────
/// Settings files that couldn't be read, until a save has put them aside.
static UNREAD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

// ── Types ─────────────────────────────────
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Never empty: the app always has somewhere to save.
    pub presets: Vec<Preset>,
    /// The `id` of the preset captures use.
    pub preset: u32,
    pub capture: Capture,
    pub hotkeys: Hotkeys,
    pub mirage: Mirage,
    pub library: Library,
    pub look: Look,
    pub preferences: Preferences,
}

/// Where and how screenshots are saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preset {
    pub id: u32,
    pub name: String,
    /// A folder of its own; without one it saves in the screenshots folder.
    pub folder: PathBuf,
    pub pattern: String,
    pub format: Format,
    /// 1 to 100, for JPG and WebP.
    pub quality: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Capture {
    /// The mouse pointer is part of the screenshot.
    pub pointer: bool,
    /// Seconds between the hotkey and the picture.
    pub delay: u32,
    /// "Full screen" takes every screen, not only the one with the pointer.
    pub all_screens: bool,
    /// The area that was selected last, on the desktop.
    pub last: Option<Area>,
    pub after: After,
    pub guides: Guides,
}

/// The lines that cross at the pointer while an area is selected, over the screen and in the magnifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Guides {
    pub on: bool,
    /// Red, green, blue.
    pub color: [u8; 3],
    /// In pixels on a screen at 100%.
    pub width: u32,
}

/// What happens to a screenshot once it's taken; any mix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct After {
    pub save: bool,
    pub copy: bool,
    pub copy_text: bool,
    pub edit: bool,
    /// Asks which preset to save with.
    pub choose: bool,
}

/// The keys that work everywhere, as `ctrl+shift+4`: any of a capture's own takes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hotkeys {
    #[serde(deserialize_with = "keys")]
    pub area: Vec<String>,
    #[serde(deserialize_with = "keys")]
    pub window: Vec<String>,
    #[serde(deserialize_with = "keys")]
    pub screen: Vec<String>,
    #[serde(deserialize_with = "keys")]
    pub again: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Mirage {
    pub on: bool,
    pub rules: Vec<Rule>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Library {
    /// The first-run question about the folder was answered.
    pub ready: bool,
    /// The screenshots folder: where every preset without a folder of its own saves.
    pub folder: PathBuf,
    /// Folders the library shows besides those screenshots go to, such as the one before.
    pub folders: Vec<PathBuf>,
}

/// Light or dark; `System` follows Windows' own setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    pub theme: Theme,
    /// Windows' own title bar instead of the app's; applies at the next start.
    pub native_frame: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    /// Look for a newer release at start and every 6 hours.
    pub check_for_updates: bool,
    /// Start, hidden, when the user signs in.
    pub start_with_system: bool,
    /// Closing the window hides it in the tray; Quit is in the tray icon's menu.
    pub close_to_tray: bool,
}

// ── Defaults ──────────────────────────────
impl Default for Preset {
    fn default() -> Preset {
        Preset {
            id: 1,
            name: "Screenshots".into(),
            folder: PathBuf::new(),
            pattern: names::DEFAULT.into(),
            format: Format::Png,
            quality: 90,
        }
    }
}

impl Default for After {
    fn default() -> After {
        After { save: true, copy: true, copy_text: false, edit: false, choose: false }
    }
}

impl Default for Guides {
    fn default() -> Guides {
        Guides { on: true, color: [33, 118, 255], width: 2 }
    }
}

impl Default for Hotkeys {
    fn default() -> Hotkeys {
        let key = |key: &str| vec![key.to_string()];
        Hotkeys {
            area: key("printscreen"),
            window: key("alt+printscreen"),
            screen: key("ctrl+printscreen"),
            again: key("shift+printscreen"),
        }
    }
}

impl Default for Mirage {
    fn default() -> Mirage {
        Mirage { on: true, rules: Vec::new() }
    }
}

impl Default for Preferences {
    fn default() -> Preferences {
        // An app for screenshots has to run to hear its keys, so it starts with Windows and closing keeps it.
        Preferences { check_for_updates: true, start_with_system: true, close_to_tray: true }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            presets: vec![Preset::default()],
            preset: 1,
            capture: Capture::default(),
            hotkeys: Hotkeys::default(),
            mirage: Mirage::default(),
            library: Library::default(),
            look: Look::default(),
            preferences: Preferences::default(),
        }
    }
}

// ── Private helpers ───────────────────────
/// A capture's hotkeys; files from before it could have several hold one, or none.
fn keys<'de, D: Deserializer<'de>>(saved: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Many(Vec<String>),
        One(Option<String>),
    }
    Ok(match Saved::deserialize(saved)? {
        Saved::Many(keys) => keys,
        Saved::One(key) => key.into_iter().collect(),
    })
}

fn part<T: DeserializeOwned + Default>(saved: &Value, name: &str) -> T {
    T::deserialize(&saved[name]).unwrap_or_default()
}

fn read(saved: &Value) -> Settings {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let mirage = &saved["mirage"];
    let mut settings = Settings {
        // One by one, so a broken preset or rule doesn't take the others with it.
        presets: list(&saved["presets"]).iter().filter_map(|one| Preset::deserialize(one).ok()).collect(),
        preset: part(saved, "preset"),
        capture: part(saved, "capture"),
        hotkeys: part(saved, "hotkeys"),
        mirage: Mirage {
            on: mirage["on"].as_bool().unwrap_or(true),
            rules: list(&mirage["rules"]).iter().filter_map(|one| Rule::deserialize(one).ok()).collect(),
        },
        library: part(saved, "library"),
        look: part(saved, "look"),
        preferences: part(saved, "preferences"),
    };
    settings.repair();
    settings
}

// ── Public API ────────────────────────────
impl Settings {
    /// Makes sure of what the app counts on: a preset at least, ids of their own, and one that's picked.
    fn repair(&mut self) {
        if self.presets.is_empty() {
            self.presets.push(Preset::default());
        }
        for at in 0..self.presets.len() {
            let id = self.presets[at].id;
            if id == 0 || self.presets[..at].iter().any(|other| other.id == id) {
                self.presets[at].id = self.free_id();
            }
            let preset = &mut self.presets[at];
            preset.quality = preset.quality.clamp(1, 100);
        }
        if !self.presets.iter().any(|preset| preset.id == self.preset) {
            self.preset = self.presets[0].id;
        }
        self.capture.delay = self.capture.delay.min(LONGEST_DELAY);
        self.capture.guides.width = self.capture.guides.width.clamp(1, WIDEST_GUIDE);
        let Hotkeys { area, window, screen, again } = &mut self.hotkeys;
        [area, window, screen, again].into_iter().for_each(|keys| keys.truncate(MOST_HOTKEYS));
        // Files from before there was one screenshots folder: the one captures went to is it.
        if self.library.folder.as_os_str().is_empty() {
            self.library.folder = self.picked().folder.clone();
        }
        for preset in &mut self.presets {
            if preset.folder == self.library.folder {
                preset.folder = PathBuf::new();
            }
        }
    }

    /// An id no preset has.
    pub fn free_id(&self) -> u32 {
        self.presets.iter().map(|preset| preset.id).max().unwrap_or(0) + 1
    }

    /// The preset captures use.
    pub fn picked(&self) -> &Preset {
        self.presets.iter().find(|preset| preset.id == self.preset).unwrap_or(&self.presets[0])
    }

    /// `preset` with the folder it saves in.
    pub fn placed(&self, preset: &Preset) -> Preset {
        let own = !preset.folder.as_os_str().is_empty();
        let folder = if own { &preset.folder } else { &self.library.folder };
        Preset { folder: folder.clone(), ..preset.clone() }
    }

    /// The preset captures use, with the folder it saves in.
    pub fn in_use(&self) -> Preset {
        self.placed(self.picked())
    }

    /// Uses another screenshots folder. The library goes on showing the one before, as its screenshots are still there.
    pub fn move_to(&mut self, folder: PathBuf) {
        let before = std::mem::replace(&mut self.library.folder, folder);
        self.library.folders.retain(|other| *other != self.library.folder);
        self.keep_showing(before);
        self.repair();
    }

    /// Adds a folder to those the library shows, unless it's shown already.
    pub fn keep_showing(&mut self, folder: PathBuf) {
        if !folder.as_os_str().is_empty() && !self.folders().iter().any(|shown| folder.starts_with(shown)) {
            self.library.folders.push(folder);
        }
    }

    /// The folders the library shows, each once, without those inside another.
    pub fn folders(&self) -> Vec<PathBuf> {
        let presets = self.presets.iter().map(|preset| &preset.folder);
        let all = presets.chain([&self.library.folder]).chain(&self.library.folders);
        let mut all: Vec<&PathBuf> = all.filter(|folder| !folder.as_os_str().is_empty()).collect();
        all.sort();
        let mut folders: Vec<PathBuf> = Vec::new();
        for folder in all {
            if !folders.iter().any(|kept| folder.starts_with(kept)) {
                folders.push(folder.clone());
            }
        }
        folders
    }
}

/// The saved settings, or the defaults when there are none yet. A file that's there but can't be read gives the defaults
/// too, and is kept: the next save puts it aside.
pub fn load(dir: &Path) -> Settings {
    let path = dir.join(FILE_NAME);
    let mut tries = 0..RETRIES;
    let text = loop {
        match fs::read_to_string(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Settings::default(),
            // Another program, such as a virus scanner, holds it for a moment.
            Err(error) if error.kind() != ErrorKind::InvalidData && tries.next().is_some() => thread::sleep(RETRY),
            text => break text.map_err(|error| error.to_string()),
        }
    };
    match text.and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string())) {
        Ok(saved) => read(&saved),
        Err(error) => {
            eprintln!("broshot: can't read {}: {error}", path.display());
            UNREAD.lock().unwrap_or_else(PoisonError::into_inner).push(path);
            Settings::default()
        }
    }
}

/// Saves the settings through a temporary file, so a crash never leaves half of one.
pub fn save(dir: &Path, settings: &Settings) -> Result<(), String> {
    let (path, temp) = (dir.join(FILE_NAME), dir.join(TEMP_NAME));
    let mut unread = UNREAD.lock().unwrap_or_else(PoisonError::into_inner);
    let mut keep_unread = || {
        if unread.contains(&path) {
            match fs::rename(&path, dir.join(BROKEN_NAME)) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                _ => unread.retain(|kept| *kept != path),
            }
        }
        Ok(())
    };
    let text = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
    fs::create_dir_all(dir)
        .and_then(|()| fs::write(&temp, text + "\n"))
        .and_then(|()| keep_unread())
        .and_then(|()| fs::rename(&temp, &path))
        .map_err(|error| format!("Can't save {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn everything_saved_comes_back() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path().join("made");
        assert_eq!(load(&dir), Settings::default());
        let mut settings = Settings::default();
        let work = Preset { id: 4, name: "Work".into(), folder: "D:/work".into(), ..Preset::default() };
        settings.presets.push(Preset { format: Format::Webp, quality: 70, pattern: "{app}".into(), ..work });
        settings.preset = 4;
        settings.capture = Capture { pointer: true, delay: 3, all_screens: true, ..Capture::default() };
        settings.capture.guides = Guides { on: false, color: [1, 2, 3], width: 5 };
        settings.capture.after = After { save: false, copy: true, copy_text: true, edit: true, choose: true };
        settings.hotkeys.again = Vec::new();
        settings.hotkeys.area.push("ctrl+shift+4".into());
        settings.mirage = Mirage { on: false, rules: vec![Rule { find: "faktura".into(), tag: "invoice".into() }] };
        settings.library = Library { ready: true, folder: "D:/shots".into(), folders: vec!["D:/old".into()] };
        settings.look = Look { theme: Theme::Dark, native_frame: true };
        settings.preferences = Preferences { check_for_updates: false, start_with_system: false, close_to_tray: false };
        save(&dir, &settings).unwrap();
        assert_eq!(load(&dir), settings);
        assert_eq!(settings.picked().name, "Work");
    }

    #[test]
    fn wrong_parts_are_repaired_and_the_rest_stays() {
        let settings = read(&json!({
            "presets": [
                { "id": 2, "name": "A", "quality": 0 },
                { "id": 2, "name": "B", "format": "webp" },
                { "id": "x" },
            ],
            "preset": 9,
            "capture": { "delay": 5000, "after": { "copy": false } },
            "hotkeys": 5,
            "mirage": { "rules": [{ "find": "a", "tag": "b" }, 7] },
            "look": { "theme": "sepia" },
            "preferences": { "closeToTray": false },
        }));
        let names: Vec<_> = settings.presets.iter().map(|preset| (preset.id, preset.name.as_str())).collect();
        assert_eq!(names, [(2, "A"), (3, "B")]);
        assert_eq!((settings.preset, settings.presets[0].quality, settings.presets[1].format), (2, 1, Format::Webp));
        assert_eq!((settings.capture.delay, settings.capture.after.copy), (LONGEST_DELAY, false));
        assert_eq!(settings.hotkeys, Hotkeys::default());
        assert_eq!((settings.mirage.on, settings.mirage.rules.len()), (true, 1));
        assert_eq!((settings.look, settings.preferences.close_to_tray), (Look::default(), false));
        assert_eq!(read(&json!([])), Settings::default());
    }

    #[test]
    fn a_broken_file_is_kept_aside() {
        for broken in [&b"{ not json"[..], &[0xff, 0xfe, 0x00]] {
            let folder = tempfile::tempdir().unwrap();
            fs::write(folder.path().join(FILE_NAME), broken).unwrap();
            assert_eq!(load(folder.path()), Settings::default());
            save(folder.path(), &Settings::default()).unwrap();
            save(folder.path(), &Settings::default()).unwrap();
            assert_eq!(fs::read(folder.path().join(BROKEN_NAME)).unwrap(), broken);
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_is_read_after_it() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = tempfile::tempdir().unwrap();
        let saved = Settings { capture: Capture { delay: 7, ..Capture::default() }, ..Settings::default() };
        save(folder.path(), &saved).unwrap();
        // As a virus scanner does: nobody else can read it meanwhile.
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(folder.path().join(FILE_NAME)).unwrap();
        let scanner = thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            drop(held);
        });
        assert_eq!(load(folder.path()), saved);
        scanner.join().unwrap();
    }

    #[test]
    fn an_older_file_gets_one_folder_and_lists_of_hotkeys() {
        let settings = read(&json!({
            "presets": [
                { "id": 1, "name": "A", "folder": "C:/shots" },
                { "id": 2, "name": "B", "folder": "C:/bugs" },
                { "id": 3, "name": "C", "folder": "C:/shots" },
            ],
            "preset": 3,
            "hotkeys": { "area": "ctrl+r", "window": null, "screen": ["f9", "alt+f9"] },
        }));
        let own: Vec<_> = settings.presets.iter().map(|preset| preset.folder.to_str().unwrap()).collect();
        assert_eq!((settings.library.folder.to_str(), own), (Some("C:/shots"), vec!["", "C:/bugs", ""]));
        assert_eq!(settings.in_use().folder, PathBuf::from("C:/shots"));
        assert_eq!(settings.placed(&settings.presets[1]).folder, PathBuf::from("C:/bugs"));
        let Hotkeys { area, window, screen, again } = &settings.hotkeys;
        assert_eq!((area.join(" "), window.len(), screen.join(" ")), ("ctrl+r".into(), 0, "f9 alt+f9".into()));
        assert_eq!(*again, Hotkeys::default().again);
    }

    #[test]
    fn another_screenshots_folder_leaves_the_one_before_in_the_library() {
        let mut settings = Settings::default();
        settings.move_to("D:/shots".into());
        assert!(settings.library.folders.is_empty(), "there was none before");
        settings.move_to("D:/new/place".into());
        assert_eq!(settings.library.folders, [PathBuf::from("D:/shots")]);
        // The folder above shows the one before.
        settings.move_to("D:/new".into());
        assert_eq!(settings.library.folders, [PathBuf::from("D:/shots")]);
        settings.move_to("D:/shots".into());
        assert_eq!(settings.library.folders, [PathBuf::from("D:/new")]);
    }

    #[test]
    fn the_library_shows_each_folder_once() {
        let mut settings = Settings::default();
        assert!(settings.folders().is_empty(), "there's no folder yet");
        settings.presets[0].folder = "C:/shots/work".into();
        settings.library.folders = vec!["C:/shots".into(), "C:/shots two".into(), "C:/shots/work".into()];
        assert_eq!(settings.folders(), [PathBuf::from("C:/shots"), "C:/shots two".into()]);
    }
}
