//! Presets: the ways to save. On the Capture page a press on one uses it for the next screenshots, and each says where its
//! files go and what they are. Its pencil opens the dialog that changes it; what's typed there shows at once.

// ── Imports ───────────────────────────────
use std::path::PathBuf;

use broshot_core::names::{self, TOKENS};
use broshot_core::picture::Format;
use broshot_core::settings::Preset;
use chrono::Local;
use iro_ui::rune::{El, ScrollSpec, TextEdit, Tx, col, el, icon, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, Chip, ChipSize, Dialog, Field, IconButton, ListItem, Segmented, SegmentedOption, SegmentedSize, Size,
    Slider, TextField, Variant, icons, tooltip,
};

use crate::app::App;
use crate::parts::rows::card_with;
use crate::theme::{color, px, words};
use crate::{folders, format};

// ── Constants ─────────────────────────────
const WIDTH: f32 = 520.0;
/// The dialog's title and buttons, and the room left around it, in points.
const AROUND: f32 = 210.0;
/// Room for the focus rings of what's at the form's edges.
const RING: f32 = 3.0;

// ── State ─────────────────────────────────
#[derive(Default)]
pub struct State {
    /// The preset whose dialog is open, by its id.
    pub editing: Option<u32>,
    /// Its name and pattern as they're typed, and whose they are.
    name: TextEdit,
    pattern: TextEdit,
    typed_of: Option<u32>,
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

fn add(s: &mut App) {
    let like = s.settings.picked().clone();
    let id = s.settings.free_id();
    let taken = |name: &str| s.settings.presets.iter().any(|preset| preset.name == name);
    let name = (1..).map(|n| if n == 1 { "New preset".into() } else { format!("New preset {n}") });
    let name: String = name.into_iter().find(|name| !taken(name)).unwrap_or_default();
    s.settings.presets.push(Preset { id, name, ..like });
    s.presets.editing = Some(id);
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

/// Where the next screenshot would go, from the name of the preset's folder on.
fn preview(s: &App, preset: &Preset) -> String {
    let folder = s.settings.placed(preset).folder;
    let path = names::path(&preset.pattern, &folder, &example(), &preset.name);
    let inside = folder.parent().and_then(|above| path.strip_prefix(above).ok()).unwrap_or(&path);
    format!("{}.{}", format::path(inside), preset.format.extension())
}

/// A preset's format, with its quality where it has one.
fn kind(preset: &Preset) -> String {
    let name = preset.format.name();
    if preset.format.has_quality() { format!("{name} {}%", preset.quality) } else { name.into() }
}

fn folder_line(s: &App, look: &Look, preset: &Preset) -> El {
    let own = !preset.folder.as_os_str().is_empty();
    let (place, about) = if own {
        (format::path(&preset.folder), None)
    } else {
        ("The screenshots folder".into(), Some(format::path(&s.settings.library.folder)))
    };
    let small = |text: String| words(look, text, "--iro-text-xs", "--iro-fg-3").wrap_anywhere();
    let place = words(look, place, "--iro-text-sm", "--iro-fg").wrap_anywhere();
    let place = col().grow(1.0).min_w(0.0).child(place).children(about.map(small));
    let browse = Button::new("Another folder").key("preset-folder").size(Size::Sm).icon(&icons::FOLDER_OPEN);
    let browse =
        browse.on_press(|_: &mut App, tx: &mut Tx| folders::pick(tx, "Choose a folder for this preset", set_folder));
    let usual = Button::new("Use the usual one").key("preset-usual-folder").size(Size::Sm).variant(Variant::Ghost);
    let usual = own.then(|| usual.on_press(|s: &mut App| set_folder(s, PathBuf::new())).build(look));
    let line = row().w_full().gap(px(look, "--iro-space-2")).items_center();
    line.child(place).children(usual).child(browse.build(look))
}

fn pattern_lines(s: &App, look: &Look, preset: &Preset) -> El {
    let small = px(look, "--iro-space-2");
    let wrong = names::problem(&s.presets.pattern.text);
    let pattern = TextField::new("preset-pattern", &s.presets.pattern).label("File name").mono(true);
    let pattern = pattern.invalid(wrong.is_some()).on_edit(|s: &mut App| &mut s.presets.pattern).build(look).w_full();
    let chips = TOKENS.map(|(token, about)| {
        let chip = Chip::new(token).key(format!("token-{token}")).size(ChipSize::Sm).on_press(move |s: &mut App| {
            s.presets.pattern.insert(&format!("{{{token}}}"));
        });
        tooltip(chip.build(look), about)
    });
    let chips = row().w_full().flex_wrap().gap(small / 2.0).role("group").label("Fields for the name").children(chips);
    let line = match &wrong {
        Some(why) => words(look, why.as_str(), "--iro-text-xs", "--iro-danger").role("alert"),
        None => words(look, preview(s, preset), "--iro-text-xs", "--iro-fg-2").selectable(true),
    };
    let hint = words(look, "A slash makes a subfolder.", "--iro-text-xs", "--iro-fg-3");
    col().w_full().gap(small).child(pattern).child(line.wrap_anywhere()).child(chips).child(hint)
}

fn format_line(look: &Look, preset: &Preset) -> El {
    let formats = Format::ALL.map(|format| SegmentedOption::new(format.name(), format.name()));
    let format =
        Segmented::new("preset-format", &formats, preset.format.name()).size(SegmentedSize::Sm).label("Format");
    let format = format.on_pick(|s: &mut App, picked: &str| {
        if let Some(format) = Format::ALL.into_iter().find(|format| format.name() == picked) {
            change(s, |preset| preset.format = format);
        }
    });
    // Beside the formats, in room of one height, so the dialog keeps its own.
    let beside = if preset.format.has_quality() {
        let slider =
            Slider::new("preset-quality", f32::from(preset.quality)).range(1.0, 100.0).step(1.0).label("Quality");
        let slider =
            slider.on_change(|s: &mut App, quality: f32| change(s, |preset| preset.quality = quality.round() as u8));
        slider.build(look).w_full()
    } else {
        words(look, "Keeps every pixel as it was.", "--iro-text-xs", "--iro-fg-3")
    };
    let beside = col().grow(1.0).min_w(0.0).min_h(px(look, "--iro-space-6") * 1.5).justify_center().child(beside);
    row().w_full().gap(px(look, "--iro-space-4")).items_center().child(format.build(look)).child(beside)
}

fn form(s: &App, look: &Look, preset: &Preset) -> El {
    let field =
        |label: &str, control: El| Field::new(label).build(look, &["iro-input"], |_, _| control.w_full()).w_full();
    let name = TextField::new("preset-name", &s.presets.name).label("Name").on_edit(|s: &mut App| &mut s.presets.name);
    col()
        .w_full()
        .gap(px(look, "--iro-space-4"))
        .child(field("Name", name.build(look)))
        .child(field("Folder", folder_line(s, look, preset)))
        .child(field("File name", pattern_lines(s, look, preset)))
        .child(field("Format", format_line(look, preset)))
}

// ── Public API ────────────────────────────
/// Keeps the preset whose dialog is open and what's typed for it the same. Says whether its fields have to be drawn.
pub fn poll(s: &mut App) -> bool {
    let Some(preset) = open(s) else {
        s.presets.typed_of = None;
        return false;
    };
    if s.presets.typed_of != Some(preset.id) {
        let preset = preset.clone();
        s.presets.typed_of = Some(preset.id);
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

/// The presets on the Capture page; the marked one saves the next screenshots.
pub fn list(s: &App, look: &Look) -> El {
    let mut before = None;
    let mut rows = Vec::new();
    for preset in &s.settings.presets {
        let (id, used) = (preset.id, preset.id == s.settings.preset);
        let mark = icon(if used { &icons::CHECK_CIRCLE } else { &icons::CIRCLE }, 18.0);
        let mark = mark.color(color(look, if used { "--iro-fg" } else { "--iro-fg-4" }));
        let edit = IconButton::new(&icons::PENCIL, format!("Edit {}", preset.name)).key(format!("edit-preset-{id}"));
        let edit = edit.on_press(move |s: &mut App| s.presets.editing = Some(id));
        let item = ListItem::new(preset.name.as_str()).key(format!("preset-{id}")).start(move |_| mark);
        let item = item.description(preview(s, preset)).meta(kind(preset)).selected(used);
        let item = item.actions(move |c| edit.build(c)).on_press(move |s: &mut App| s.settings.preset = id);
        let item = if let Some(before) = before { item.follows(before) } else { item };
        before = Some(used);
        rows.push(item.build(look));
    }
    let new = Button::new("New preset").key("new-preset").size(Size::Sm).variant(Variant::Ghost).icon(&icons::PLUS);
    card_with(look, &icons::FOLDER_SETTINGS, "Presets", Some(new.on_press(add).build(look)), rows)
}

/// The dialog of the preset that's being changed.
pub fn dialog(s: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(preset) = open(s) else { return };
    let height = (s.room.height() - AROUND).max(120.0);
    let body = col().mx(-RING).my(-RING).max_h(height).scroll(ScrollSpec::default()).key("preset-form");
    let body = col().w_full().child(body.child(form(s, look, preset).px(RING).py(RING)));
    let away = Button::new("Remove").key("remove-preset").variant(Variant::Ghost).icon(&icons::TRASH);
    let away = away.disabled(s.settings.presets.len() < 2).on_press(remove);
    let done = Button::new("Done").key("preset-done").variant(Variant::Primary);
    let done = done.on_press(|s: &mut App| s.presets.editing = None);
    let footer = move |c: &std::rc::Rc<iro_ui::Computed>| {
        row().w_full().items_center().child(away.build(c)).child(el().grow(1.0)).child(done.build(c))
    };
    let dialog = Dialog::new("edit-preset", true).title("Edit preset").width(WIDTH).body(|_| body).footer(footer);
    dialog.on_close(|s: &mut App| s.presets.editing = None).build(look, layer);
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
    fn a_press_on_a_preset_uses_it() {
        let mut rt = fake::window(fake::app());
        rt.click("preset-3");
        rt.frame(0.3);
        assert_eq!((rt.state.settings.preset, rt.state.presets.editing), (3, None));
        rt.click("edit-preset-2");
        assert_eq!((rt.state.settings.preset, rt.state.presets.editing), (3, Some(2)));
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
        assert!(preview.starts_with("Screenshots\\") && preview.ends_with("\\Firefox.png"), "{preview}");
    }

    #[test]
    fn presets_come_and_go_and_one_always_stays() {
        let mut s = fake::app();
        let count = s.settings.presets.len();
        add(&mut s);
        assert_eq!((s.settings.presets.len(), open(&s).unwrap().name.as_str()), (count + 1, "New preset"));
        for _ in 0..count + 3 {
            s.presets.editing = Some(s.settings.presets[0].id);
            remove(&mut s);
        }
        assert_eq!(s.settings.presets.len(), 1);
        assert_eq!(s.settings.preset, s.settings.presets[0].id);
    }
}
