//! Presets page: the ways to save on the left, and the one that's open on the right: its folder, how files are named, and
//! their format. The name shows as it would come out while it's typed.

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};

use broshot_core::names::{self, TOKENS};
use broshot_core::picture::Format;
use broshot_core::settings::Preset;
use chrono::Local;
use iro_ui::rune::{El, TextEdit, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, Chip, ChipSize, Field, ListItem, Panel, Segmented, SegmentedOption, SegmentedSize, Size, Slider, TextField,
    Variant, icons, tooltip,
};

use crate::app::{App, View};
use crate::shell::page;
use crate::theme::{px, title, unhovered, words};
use crate::{folders, format};

// ── Constants ─────────────────────────────
/// The list's width, in points.
const LIST: f32 = 230.0;
/// Under this width of the window the list is over the form.
const NARROW: f32 = 760.0;

// ── State ─────────────────────────────────
#[derive(Default)]
pub struct State {
    /// The preset that's open, by its id; none for the one captures use.
    open: Option<u32>,
    /// Its name and pattern as they're typed, and whose they are.
    name: TextEdit,
    pattern: TextEdit,
    typed_of: Option<u32>,
    /// Why the folder of the first run can't be used.
    pub folder_error: Option<String>,
}

// ── Private helpers ───────────────────────
fn open(s: &App) -> &Preset {
    let id = s.presets.open.unwrap_or(s.settings.preset);
    s.settings.presets.iter().find(|preset| preset.id == id).unwrap_or(s.settings.picked())
}

fn change(s: &mut App, change: impl FnOnce(&mut Preset)) {
    let id = open(s).id;
    if let Some(preset) = s.settings.presets.iter_mut().find(|preset| preset.id == id) {
        change(preset);
    }
}

fn select(s: &mut App, id: u32) {
    s.presets.open = Some(id);
}

fn set_folder(s: &mut App, folder: PathBuf) {
    let before = open(s).folder.clone();
    change(s, |preset| preset.folder = folder);
    keep_folder(s, before);
}

/// The library goes on showing a folder that no preset has any more: its screenshots are still there.
fn keep_folder(s: &mut App, folder: PathBuf) {
    let covered = s.settings.folders().iter().any(|other| folder.starts_with(other));
    if !folder.as_os_str().is_empty() && !covered {
        s.settings.library.folders.push(folder);
    }
    crate::library::look(s);
}

fn add(s: &mut App) {
    let like = open(s).clone();
    let id = s.settings.free_id();
    let taken = |name: &str| s.settings.presets.iter().any(|preset| preset.name == name);
    let name = (1..).map(|n| if n == 1 { "New preset".into() } else { format!("New preset {n}") });
    let name: String = name.into_iter().find(|name| !taken(name)).unwrap_or_default();
    s.settings.presets.push(Preset { id, name, ..like });
    select(s, id);
}

/// Takes the open preset away; its screenshots stay, in the library too.
fn remove(s: &mut App) {
    if s.settings.presets.len() < 2 {
        return;
    }
    let (id, folder) = (open(s).id, open(s).folder.clone());
    s.settings.presets.retain(|preset| preset.id != id);
    if s.settings.preset == id {
        s.settings.preset = s.settings.presets[0].id;
    }
    s.presets.open = None;
    keep_folder(s, folder);
}

/// A made-up screenshot, to show what a pattern makes of it.
fn example() -> names::Shot {
    names::Shot { taken: Local::now(), app: "Firefox".into(), title: "Invoice 2026".into(), width: 1920, height: 1080 }
}

/// Where the next screenshot would go, from the preset's folder on.
fn preview(preset: &Preset) -> String {
    let path = names::path(&preset.pattern, &preset.folder, &example(), &preset.name);
    let inside = path.strip_prefix(&preset.folder).unwrap_or(&path);
    format!("{}.{}", format::path(inside), preset.format.extension())
}

fn shown(folder: &Path) -> String {
    if folder.as_os_str().is_empty() { "No folder yet".into() } else { format::path(folder) }
}

fn list(s: &App, look: &Look) -> El {
    let now = open(s).id;
    let mut before = None;
    let rows: Vec<El> = s
        .settings
        .presets
        .iter()
        .map(|preset| {
            let id = preset.id;
            let item = ListItem::new(preset.name.as_str()).key(format!("preset-{id}")).icon(&icons::FOLDER);
            let item = if id == s.settings.preset { item.description("Used for screenshots") } else { item };
            let item = item.selected(id == now).on_press(move |s: &mut App| select(s, id));
            let item = if let Some(before) = before { item.follows(before == now) } else { item };
            before = Some(id);
            item.build(look)
        })
        .collect();
    let new = Button::new("New preset").key("new-preset").size(Size::Sm).icon(&icons::PLUS).on_press(add);
    let rows = col().w_full().role("list").label("Presets").children(rows);
    col().w_full().gap(px(look, "--iro-space-3")).child(rows).child(row().child(new.build(look)))
}

fn form(s: &App, look: &Look) -> El {
    let preset = open(s);
    let small = px(look, "--iro-space-2");
    let field =
        |label: &str, control: El| Field::new(label).build(look, &["iro-input"], |_, _| control.w_full()).w_full();

    let name = TextField::new("preset-name", &s.presets.name).label("Name").on_edit(|s: &mut App| &mut s.presets.name);
    let folder = words(look, shown(&preset.folder), "--iro-text-sm", "--iro-fg").wrap_anywhere().selectable(true);
    let browse = Button::new("Choose").key("preset-folder").size(Size::Sm).icon(&icons::FOLDER_OPEN);
    let browse =
        browse.on_press(|_: &mut App, tx: &mut Tx| folders::pick(tx, "Choose a folder for this preset", set_folder));
    let folder = row()
        .w_full()
        .gap(small)
        .items_center()
        .child(col().grow(1.0).min_w(0.0).child(folder))
        .child(browse.build(look));

    let wrong = names::problem(&s.presets.pattern.text);
    let pattern = TextField::new("preset-pattern", &s.presets.pattern).label("File name").mono(true);
    let pattern = pattern.invalid(wrong.is_some()).on_edit(|s: &mut App| &mut s.presets.pattern).build(look).w_full();
    let chips = TOKENS.map(|(token, about)| {
        let chip = Chip::new(token).key(format!("token-{token}")).size(ChipSize::Sm).on_press(move |s: &mut App| {
            s.presets.pattern.insert(&format!("{{{token}}}"));
        });
        tooltip(chip.build(look), about)
    });
    let chips = row().w_full().flex_wrap().gap(small).role("group").label("Fields for the name").children(chips);
    let line = match &wrong {
        Some(why) => words(look, why.as_str(), "--iro-text-sm", "--iro-danger").role("alert"),
        None => words(look, preview(preset), "--iro-text-sm", "--iro-fg-2").selectable(true),
    };
    let hint = words(look, "A slash makes a subfolder.", "--iro-text-xs", "--iro-fg-3");
    let pattern = col().w_full().gap(small).child(pattern).child(line.wrap_anywhere()).child(chips).child(hint);

    let formats = Format::ALL.map(|format| SegmentedOption::new(format.name(), format.name()));
    let format =
        Segmented::new("preset-format", &formats, preset.format.name()).size(SegmentedSize::Sm).label("Format");
    let format = format.on_pick(|s: &mut App, picked: &str| {
        if let Some(format) = Format::ALL.into_iter().find(|format| format.name() == picked) {
            change(s, |preset| preset.format = format);
        }
    });
    let quality = preset.format.has_quality().then(|| {
        let slider =
            Slider::new("preset-quality", f32::from(preset.quality)).range(1.0, 100.0).step(1.0).label("Quality");
        slider
            .on_change(|s: &mut App, quality: f32| change(s, |preset| preset.quality = quality.round() as u8))
            .build(look)
    });
    let about = (!preset.format.has_quality())
        .then(|| words(look, "PNG keeps every pixel as it was.", "--iro-text-sm", "--iro-fg-3"));
    let format = col()
        .w_full()
        .gap(small)
        .items_start()
        .child(format.build(look))
        .children(quality.map(El::w_full))
        .children(about);

    let id = preset.id;
    let used = id == s.settings.preset;
    let use_it =
        Button::new(if used { "Used for screenshots" } else { "Use for screenshots" }).key("use-preset").size(Size::Sm);
    let use_it = use_it.variant(Variant::Primary).disabled(used).on_press(move |s: &mut App| s.settings.preset = id);
    let away = Button::new("Remove").key("remove-preset").size(Size::Sm).variant(Variant::Ghost).icon(&icons::TRASH);
    let away = away.disabled(s.settings.presets.len() < 2).on_press(remove);
    let end = row()
        .w_full()
        .gap(small)
        .items_center()
        .child(use_it.build(look))
        .child(el().grow(1.0))
        .child(away.build(look));

    let inside = col()
        .w_full()
        .gap(px(look, "--iro-space-5"))
        .child(title(look, preset.name.as_str()).truncate())
        .child(field("Name", name.build(look)))
        .child(field("Folder", folder))
        .child(field("File name", pattern))
        .child(field("Format", format))
        .child(end);
    unhovered(Panel::new().build(look, |_| inside).w_full())
}

// ── Public API ────────────────────────────
/// Keeps the open preset and what's typed for it the same. Says whether another one's fields have to be drawn.
pub fn poll(s: &mut App) -> bool {
    let id = open(s).id;
    if s.presets.typed_of != Some(id) {
        let preset = open(s).clone();
        s.presets.typed_of = Some(id);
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

pub fn view(s: &App, look: &Look) -> El {
    let gap = px(look, "--iro-space-4");
    let (list, form) = (list(s, look), form(s, look));
    let both = if s.room.under(NARROW) {
        col().w_full().gap(gap).child(list).child(form)
    } else {
        let list = col().w(LIST).min_w(LIST).child(list);
        row().w_full().gap(gap * 1.5).items_start().child(list).child(col().grow(1.0).min_w(0.0).child(form))
    };
    page::scrolling(s, look, View::Presets, 900.0, vec![both])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn a_preset_that_moves_leaves_its_old_folder_in_the_library() {
        let mut s = fake::app();
        let before = open(&s).folder.clone();
        set_folder(&mut s, "D:/new/place".into());
        assert_eq!(s.settings.library.folders, [before]);
        // Nothing is lost by moving up: the folder above shows the one before.
        set_folder(&mut s, "D:/new".into());
        assert_eq!(s.settings.library.folders.len(), 1);
    }

    #[test]
    fn a_wrong_name_is_said_and_not_taken_over() {
        let mut s = fake::app();
        poll(&mut s);
        s.presets.pattern = TextEdit::new("{nonsense}");
        poll(&mut s);
        assert_eq!(open(&s).pattern, names::DEFAULT);
        s.presets.pattern = TextEdit::new("{year}/{app}");
        poll(&mut s);
        assert_eq!(open(&s).pattern, "{year}/{app}");
        assert!(preview(open(&s)).ends_with("\\Firefox.png"), "{}", preview(open(&s)));
    }

    #[test]
    fn presets_come_and_go_and_one_always_stays() {
        let mut s = fake::app();
        let count = s.settings.presets.len();
        add(&mut s);
        assert_eq!((s.settings.presets.len(), open(&s).name.as_str()), (count + 1, "New preset"));
        for _ in 0..count + 3 {
            remove(&mut s);
        }
        assert_eq!(s.settings.presets.len(), 1);
        assert_eq!(s.settings.preset, s.settings.presets[0].id);
    }
}
