//! Dialog: changes one preset. A file's name and its subfolders are picked from ready ones, shown as what they make of a
//! screenshot; only "Custom…" shows the pattern behind them.

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::rc::Rc;

use broshot_core::names::{self, READY_FOLDERS, READY_NAMES, TOKENS};
use broshot_core::picture::Format;
use broshot_core::settings::Preset;
use iro_ui::rune::{El, ScrollSpec, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, Chip, ChipSize, Computed, Dialog, IconButton, Segmented, SegmentedOption, SelectOption, Size, Slider,
    TextField, Variant, icons, tooltip,
};

use super::{CUSTOM, change, made_of, open, preview, remove, set_folder, use_folders, use_name};
use crate::app::App;
use crate::parts::{fields, rows};
use crate::theme::{px, words};
use crate::{folders, format, motion};

// ── Constants ─────────────────────────────
const WIDTH: f32 = 520.0;
/// The width of the open list of names: that of its field.
const LIST: f32 = 362.0;
/// The dialog's title and buttons, and the room left around it, in points.
const AROUND: f32 = 210.0;
/// Room for the focus rings of what's at the form's edges.
const RING: f32 = 3.0;
/// What the ready names say of themselves beside their example, in their order.
const NAMES: [&str; 3] = ["App, date, time", "Date, time", "Window title"];
/// The same for the ready subfolders.
const FOLDERS: [&str; 4] = ["None", "Year", "Month", "Day"];
/// What each field of a name is called: the ones most names have, then the rest.
const USUAL: [(&str, &str); 5] =
    [("date", "Date"), ("time", "Time"), ("app", "App"), ("title", "Window title"), ("year", "Year")];
const REST: [(&str, &str); 8] = [
    ("month", "Month"),
    ("day", "Day"),
    ("hour", "Hour"),
    ("minute", "Minute"),
    ("second", "Second"),
    ("width", "Width"),
    ("height", "Height"),
    ("preset", "This name"),
];

// ── Private helpers ───────────────────────
/// Where they're saved, with the way to another folder and back to the usual one.
fn folder(s: &App, look: &Look, preset: &Preset) -> El {
    let small = px(look, "--iro-space-2");
    let path = s.settings.placed(preset).folder;
    let name = words(look, format::short(&path), "--iro-text-sm", "--iro-fg").wrap_anywhere();
    let usual = IconButton::new(&icons::UNDO, "Back to the usual folder").key("usual-folder");
    let usual = usual.on_press(|s: &mut App| set_folder(s, PathBuf::new()));
    let usual = (!preset.folder.as_os_str().is_empty()).then(|| usual.build(look));
    let pick = |_: &mut App, tx: &mut Tx| folders::pick(tx, "Choose a folder for these screenshots", set_folder);
    let pick = Button::new("Change…").key("preset-folder").icon(&icons::FOLDER_EDIT).on_press(pick);
    let name = tooltip(col().min_w(0.0).child(name), format::path(&path));
    let line = row().w_full().gap(small).items_center().child(name).child(el().grow(1.0));
    line.children(usual).child(pick.build(look))
}

/// The ready names as they'd be now, and the way to a pattern of one's own.
fn file_name(s: &App, look: &Look, preset: &Preset, layer: &mut Vec<El>) -> El {
    let ready = READY_NAMES.iter().zip(NAMES);
    let mut options: Vec<SelectOption> =
        ready.map(|(name, about)| SelectOption::new(*name, made_of(name, preset)).hint(about)).collect();
    // Without an icon, as the others: the field's parts trade places when only some have one, and the words turn.
    options.push(SelectOption::new(CUSTOM, "Custom…"));
    let now = names::ready(&s.presets.pattern.text).filter(|_| !s.presets.custom).map_or(CUSTOM, |(_, name)| name);
    let list = fields::select(s, "file-name", &options, now, use_name).label("File name").width(LIST);
    list.build(look, layer).w_full()
}

fn subfolders(s: &App, look: &Look) -> El {
    let options: Vec<SegmentedOption> =
        READY_FOLDERS.iter().zip(FOLDERS).map(|(folders, name)| SegmentedOption::new(*folders, name)).collect();
    let now = names::ready(&s.presets.pattern.text).map_or("", |(folders, _)| folders);
    row().child(Segmented::new("subfolders", &options, now).label("Subfolders").on_pick(use_folders).build(look))
}

fn chips(look: &Look, fields: &[(&'static str, &'static str)]) -> Vec<El> {
    let chip = |(token, name): &(&'static str, &'static str)| {
        let token = *token;
        let about = TOKENS.iter().find(|(one, _)| *one == token).map_or("", |(_, about)| about);
        let chip = Chip::new(*name).key(format!("token-{token}")).size(ChipSize::Sm);
        let chip = chip.on_press(move |s: &mut App| s.presets.pattern.insert(&format!("{{{token}}}")));
        tooltip(chip.build(look), about)
    };
    fields.iter().map(chip).collect()
}

/// The pattern itself, with buttons for what it can hold.
fn pattern(s: &App, look: &Look) -> El {
    let small = px(look, "--iro-space-2");
    let wrong = names::problem(&s.presets.pattern.text);
    let field = TextField::new("preset-pattern", &s.presets.pattern).label("Name pattern").mono(true);
    let field = field.invalid(wrong.is_some()).on_edit(|s: &mut App| &mut s.presets.pattern).build(look).w_full();
    let all = s.presets.all_fields;
    let (label, chevron) = if all { ("Less", &icons::CHEVRON_UP) } else { ("More", &icons::CHEVRON_DOWN) };
    let more = Button::new(label).key("more-fields").size(Size::Sm).variant(Variant::Ghost).icon_end(chevron);
    let more = more.on_press(|s: &mut App| s.presets.all_fields = !s.presets.all_fields).build(look);
    let line = || row().w_full().flex_wrap().gap(small).items_center();
    let rest = all.then(|| col().w_full().pb(small).child(line().children(chips(look, &REST))));
    let about = match wrong {
        Some(why) => words(look, why, "--iro-text-sm", "--iro-danger").wrap().role("alert"),
        None => words(look, "A / makes a subfolder.", "--iro-text-sm", "--iro-fg-2").wrap(),
    };
    let fields = col().w_full().role("group").label("Add to the name");
    let fields = fields.child(line().pb(small).children(chips(look, &USUAL)));
    let fields = fields.child(motion::fold(look, "rest-of-fields", rest));
    // The button's words start where the ones over it do.
    let end = line().child(more.ml(-px(look, "--iro-control-pad-sm"))).child(about);
    col().w_full().child(field.mb(small)).child(fields).child(end)
}

fn file_type(look: &Look, preset: &Preset) -> El {
    let formats = Format::ALL.map(|format| SegmentedOption::new(format.name(), format.name()));
    let format = Segmented::new("preset-format", &formats, preset.format.name()).label("File type");
    let format = format.on_pick(|s: &mut App, picked: &str| {
        if let Some(format) = Format::ALL.into_iter().find(|format| format.name() == picked) {
            change(s, |preset| preset.format = format);
        }
    });
    // Its name and number are over the slider; without one the line is as high, so the dialog keeps its height.
    let (key, beside) = if preset.format.has_quality() {
        let slider =
            Slider::new("preset-quality", f32::from(preset.quality)).range(1.0, 100.0).step(1.0).label("Quality");
        let slider =
            slider.on_change(|s: &mut App, quality: f32| change(s, |preset| preset.quality = quality.round() as u8));
        ("quality", slider.build(look))
    } else {
        ("exact", el())
    };
    let beside = motion::swap(look, key, beside.w_full());
    let beside = col().grow(1.0).min_w(0.0).min_h(px(look, "--iro-control-lg")).justify_center().child(beside);
    row().w_full().gap(px(look, "--iro-space-4")).items_center().child(format.build(look)).child(beside)
}

fn form(s: &App, look: &Look, preset: &Preset, layer: &mut Vec<El>) -> El {
    let gap = px(look, "--iro-space-3");
    let line = |name: &str, control: El| col().w_full().pb(gap).child(rows::named(look, name, control));
    let name = TextField::new("preset-name", &s.presets.name).label("Name").on_edit(|s: &mut App| &mut s.presets.name);
    let custom = s.presets.custom;
    let own = custom.then(|| line("", pattern(s, look)));
    let ready = (!custom).then(|| line("Subfolders", subfolders(s, look)));
    let made = format!("Saves as {}", preview(s, preset));
    col()
        .w_full()
        .child(line("Name", name.build(look).w_full()))
        .child(line("Folder", folder(s, look, preset)))
        .child(line("File name", file_name(s, look, preset, layer)))
        .child(motion::fold(look, "own-pattern", own))
        .child(motion::fold(look, "ready-subfolders", ready))
        .child(line("File type", file_type(look, preset)))
        .child(words(look, made, "--iro-text-sm", "--iro-fg-2").wrap_anywhere().selectable(true).key("saves-as"))
}

// ── Public API ────────────────────────────
/// The dialog of the preset that's being changed.
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(preset) = open(s) else { return };
    let height = (s.room.height() - AROUND).max(120.0);
    let body = col().mx(-RING).my(-RING).max_h(height).scroll(ScrollSpec::default()).key("preset-form");
    // In a low window it says that there's more under it.
    let body = body.scroll_edge_fade(px(look, "--iro-space-6"));
    // Its open list lies over the dialog, so it comes after it.
    let mut over = Vec::new();
    let body = col().w_full().child(body.child(form(s, look, preset, &mut over).px(RING).py(RING)));
    let away = Button::new("Remove").key("remove-preset").variant(Variant::Ghost).icon(&icons::TRASH);
    let away = (s.settings.presets.len() > 1).then(|| away.on_press(remove));
    let done = Button::new("Done").key("preset-done").variant(Variant::Primary);
    let done = done.on_press(|s: &mut App| s.presets.editing = None);
    let footer = move |c: &Rc<Computed>| {
        let away = away.map(|away| away.build(c));
        row().w_full().items_center().children(away).child(el().grow(1.0)).child(done.build(c))
    };
    let dialog = Dialog::new("edit-preset", true).title(format!("Save to {}", preset.name)).width(WIDTH);
    let dialog = dialog.body(|_| body).footer(footer);
    dialog.on_close(|s: &mut App| s.presets.editing = None).build(look, layer);
    layer.extend(over);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_of_a_name_can_be_added() {
        let shown: Vec<&str> = USUAL.iter().chain(&REST).map(|(token, _)| *token).collect();
        assert_eq!(shown.len(), TOKENS.len());
        assert!(TOKENS.iter().all(|(token, _)| shown.contains(token)));
    }
}
