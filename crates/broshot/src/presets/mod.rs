//! Presets: the ways to save, which the window calls places: a folder, a name for the files, and their type. One is picked
//! on the Capture page; they come, go and change in Settings. What's typed in a preset's dialog counts at once.

mod dialog;

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};

use broshot_core::names;
use broshot_core::settings::Preset;
use chrono::Local;
use iro_ui::rune::TextEdit;

pub use dialog::view as dialog;

use crate::app::App;
use crate::format;

// ── Constants ─────────────────────────────
/// The choice of a name that shows its pattern. No ready name is called that.
const CUSTOM: &str = "custom";

// ── State ─────────────────────────────────
#[derive(Default)]
pub struct State {
    /// The preset whose dialog is open, by its id.
    pub editing: Option<u32>,
    /// Its name and pattern as they're typed, and whose they are.
    name: TextEdit,
    pattern: TextEdit,
    typed_of: Option<u32>,
    /// The dialog shows the pattern itself, also when it's a ready one: "Custom…" was picked.
    custom: bool,
    /// It shows every field for a file's name.
    all_fields: bool,
}

/// Where the next screenshot goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    /// To the preset with this id.
    To(u32),
    /// It's asked for each time.
    Asks,
    Nowhere,
}

// ── Private helpers ───────────────────────
fn open(s: &App) -> Option<&Preset> {
    s.settings.presets.iter().find(|preset| Some(preset.id) == s.presets.editing)
}

fn change(s: &mut App, change: impl FnOnce(&mut Preset)) {
    let id = s.presets.editing;
    if let Some(preset) = s.settings.presets.iter_mut().find(|preset| Some(preset.id) == id) {
        change(preset);
    }
}

/// Gives the open preset a folder of its own; the screenshots folder is none of its own. The library goes on showing the
/// one it had: its screenshots are still there.
fn set_folder(s: &mut App, folder: PathBuf) {
    let folder = if folder == s.settings.library.folder { PathBuf::new() } else { folder };
    let mut before = PathBuf::new();
    change(s, |preset| before = std::mem::replace(&mut preset.folder, folder));
    s.settings.keep_showing(before);
    crate::library::look(s);
}

/// Gives the open preset `pattern`, and the field of its dialog too.
fn set_pattern(s: &mut App, pattern: String) {
    s.presets.pattern = TextEdit::new(pattern.as_str());
    change(s, |preset| preset.pattern = pattern);
}

/// A name was picked: a ready one, in the subfolders there were if those are ready ones too, or the pattern itself, which
/// begins as what there was.
fn use_name(s: &mut App, picked: &str) {
    s.presets.custom = picked == CUSTOM;
    if !s.presets.custom {
        let folders = names::ready_folders(&s.presets.pattern.text).unwrap_or_default();
        set_pattern(s, format!("{folders}{picked}"));
    }
}

/// Subfolders were picked, for the ready name there is.
fn use_folders(s: &mut App, folders: &str) {
    if let Some((_, name)) = names::ready(&s.presets.pattern.text) {
        set_pattern(s, format!("{folders}{name}"));
    }
}

/// Takes the open preset away; its screenshots stay, in the library too.
fn remove(s: &mut App) {
    let Some(Preset { id, folder, .. }) = open(s).cloned().filter(|_| s.settings.presets.len() > 1) else { return };
    s.settings.presets.retain(|preset| preset.id != id);
    if s.settings.preset == id {
        s.settings.preset = s.settings.presets[0].id;
    }
    s.presets.editing = None;
    s.settings.keep_showing(folder);
    crate::library::look(s);
}

/// A made-up screenshot, to show what a pattern makes of it.
fn example() -> names::Shot {
    names::Shot { taken: Local::now(), app: "Firefox".into(), title: "Invoice 2026".into(), width: 1920, height: 1080 }
}

/// What a pattern without subfolders makes of the example.
fn made_of(name: &str, preset: &Preset) -> String {
    format::path(&names::path(name, Path::new(""), &example(), &preset.name))
}

/// Where the next screenshot would go, from the name of the preset's folder on.
fn preview(s: &App, preset: &Preset) -> String {
    let folder = s.settings.placed(preset).folder;
    let path = names::path(&preset.pattern, &folder, &example(), &preset.name);
    let inside = folder.parent().and_then(|above| path.strip_prefix(above).ok()).unwrap_or(&path);
    format!("{}.{}", format::path(inside), preset.format.extension())
}

// ── Public API ────────────────────────────
/// Where the next screenshot goes. With one preset there's nothing to ask.
pub fn goes(s: &App) -> Goes {
    let after = s.settings.capture.after;
    match (after.save, after.choose && s.settings.presets.len() > 1) {
        (false, _) => Goes::Nowhere,
        (true, true) => Goes::Asks,
        (true, false) => Goes::To(s.settings.picked().id),
    }
}

/// Turns saving on or off. Off, a screenshot is only on the clipboard or in the editor.
pub fn flip_saving(s: &mut App) {
    s.settings.capture.after.save = !s.settings.capture.after.save;
}

/// Makes a new one, like the one that's picked, and opens its dialog; gives its id.
pub fn add(s: &mut App) -> u32 {
    let like = s.settings.picked().clone();
    let id = s.settings.free_id();
    let taken = |name: &str| s.settings.presets.iter().any(|preset| preset.name == name);
    let name = (1..).map(|n| if n == 1 { "New place".into() } else { format!("New place {n}") });
    let name: String = name.into_iter().find(|name| !taken(name)).unwrap_or_default();
    s.settings.presets.push(Preset { id, name, ..like });
    s.presets.editing = Some(id);
    id
}

/// Keeps the preset whose dialog is open and what's typed for it the same. Says whether its fields have to be drawn.
pub fn poll(s: &mut App) -> bool {
    let Some(preset) = open(s) else {
        s.presets.typed_of = None;
        return false;
    };
    if s.presets.typed_of != Some(preset.id) {
        let preset = preset.clone();
        (s.presets.typed_of, s.presets.all_fields) = (Some(preset.id), false);
        s.presets.custom = names::ready(&preset.pattern).is_none();
        (s.presets.name, s.presets.pattern) = (TextEdit::new(preset.name), TextEdit::new(preset.pattern));
        return true;
    }
    let (name, pattern) = (s.presets.name.text.trim().to_string(), s.presets.pattern.text.clone());
    change(s, |preset| {
        // What can't be used isn't taken over: the last one that could stays.
        if !name.is_empty() && preset.name != name {
            preset.name = name;
        }
        if names::problem(&pattern).is_none() && preset.pattern != pattern {
            preset.pattern = pattern;
        }
    });
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    fn editing(id: u32) -> App {
        let mut s = fake::app();
        s.presets.editing = Some(id);
        poll(&mut s);
        s
    }

    #[test]
    fn the_pencil_opens_the_dialog_of_the_place_that_is_picked() {
        let mut s = fake::app();
        s.settings.preset = 3;
        let mut rt = fake::window(s);
        rt.click("change-place");
        assert_eq!((rt.state.settings.preset, rt.state.presets.editing), (3, Some(3)));
    }

    #[test]
    fn a_preset_that_moves_leaves_its_old_folder_in_the_library() {
        let mut s = editing(2);
        let before = open(&s).unwrap().folder.clone();
        set_folder(&mut s, "D:/new".into());
        assert_eq!(s.settings.library.folders, [before]);
        // Back in the screenshots folder it follows that one.
        let usual = s.settings.library.folder.clone();
        set_folder(&mut s, usual);
        assert_eq!(open(&s).unwrap().folder, PathBuf::new());
    }

    #[test]
    fn a_wrong_name_is_said_and_not_taken_over() {
        let mut s = editing(1);
        s.presets.pattern = TextEdit::new("{nonsense}");
        poll(&mut s);
        assert_eq!(open(&s).unwrap().pattern, names::DEFAULT);
        s.presets.pattern = TextEdit::new("{year}/{app}");
        poll(&mut s);
        let preset = open(&s).unwrap();
        assert_eq!(preset.pattern, "{year}/{app}");
        let preview = preview(&s, preset);
        assert!(preview.starts_with("Broshot\\") && preview.ends_with("\\Firefox.png"), "{preview}");
    }

    #[test]
    fn opening_and_closing_the_dialog_changes_no_pattern() {
        for pattern in
            [names::DEFAULT, "{title}", "{year}\\{title}", " {app} ", "{date}/{app}_{time}", "{nonsense}", ""]
        {
            let mut s = fake::app();
            s.settings.presets[0].pattern = pattern.into();
            let before = s.settings.clone();
            s.presets.editing = Some(1);
            let mut rt = fake::window(s);
            rt.frame(0.5);
            poll(&mut rt.state);
            assert_eq!(rt.state.presets.custom, names::ready(pattern).is_none(), "{pattern:?}");
            rt.click("preset-done");
            rt.frame(0.5);
            assert_eq!(rt.state.presets.editing, None);
            assert_eq!(rt.state.settings, before, "{pattern:?}");
        }
    }

    #[test]
    fn a_ready_name_keeps_ready_subfolders_and_custom_begins_as_what_there_was() {
        let mut s = editing(1);
        let now = |s: &App| open(s).unwrap().pattern.clone();
        use_name(&mut s, "{title}");
        assert_eq!(now(&s), "{year}/{month}/{title}");
        use_folders(&mut s, "");
        assert_eq!(now(&s), "{title}");
        use_folders(&mut s, "{year}/");
        use_name(&mut s, CUSTOM);
        poll(&mut s);
        assert_eq!((now(&s).as_str(), s.presets.custom), ("{year}/{title}", true), "it stays until something is typed");
        s.presets.pattern = TextEdit::new("{app}/{title}");
        poll(&mut s);
        assert_eq!(now(&s), "{app}/{title}");
        use_name(&mut s, "{date}_{time}");
        assert_eq!((now(&s).as_str(), s.presets.custom), ("{date}_{time}", false), "its folders were no ready ones");
    }

    #[test]
    fn a_name_is_picked_from_the_list_in_the_dialog() {
        let mut s = fake::app();
        s.presets.editing = Some(1);
        poll(&mut s);
        let mut rt = fake::window(s);
        rt.frame(0.5);
        rt.click_by_role("combobox", "File name");
        rt.frame(0.5);
        rt.click("file-name-option-{title}");
        rt.frame(0.5);
        assert_eq!(rt.state.settings.presets[0].pattern, "{year}/{month}/{title}");
        rt.click_by_role("radio", "None");
        assert_eq!(rt.state.settings.presets[0].pattern, "{title}");
    }

    #[test]
    fn presets_come_and_go_and_one_always_stays() {
        let mut s = fake::app();
        let count = s.settings.presets.len();
        add(&mut s);
        assert_eq!((s.settings.presets.len(), open(&s).unwrap().name.as_str()), (count + 1, "New place"));
        for _ in 0..count + 3 {
            s.presets.editing = Some(s.settings.presets[0].id);
            remove(&mut s);
        }
        assert_eq!(s.settings.presets.len(), 1);
        assert_eq!(s.settings.preset, s.settings.presets[0].id);
    }
}
