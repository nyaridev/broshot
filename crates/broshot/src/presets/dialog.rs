//! Dialog: changes one preset. An example says what comes out, so the pattern never has to be read; the fields most names
//! have are there by name, the rest a click away.

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::rc::Rc;

use broshot_core::names::{self, TOKENS};
use broshot_core::picture::Format;
use broshot_core::settings::Preset;
use iro_ui::rune::{El, ScrollSpec, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, Chip, ChipSize, Computed, Dialog, Field, Segmented, SegmentedOption, SegmentedSize, Size, Slider,
    TextField, Variant, icons, tooltip,
};

use super::{change, open, preview, remove, set_folder};
use crate::app::App;
use crate::theme::{color, hint, px, words};
use crate::{folders, format, motion};

// ── Constants ─────────────────────────────
const WIDTH: f32 = 520.0;
/// The dialog's title and buttons, and the room left around it, in points.
const AROUND: f32 = 210.0;
/// Room for the focus rings of what's at the form's edges.
const RING: f32 = 3.0;
const USUAL_FOLDER: &str = "Screenshots folder";
const OWN_FOLDER: &str = "Another folder";
/// What each field of a name is called: the ones most names have, then the rest.
const USUAL: [(&str, &str); 6] = [
    ("date", "Date"),
    ("time", "Time"),
    ("app", "App"),
    ("title", "Window title"),
    ("year", "Year"),
    ("month", "Month"),
];
const REST: [(&str, &str); 7] = [
    ("day", "Day"),
    ("hour", "Hour"),
    ("minute", "Minute"),
    ("second", "Second"),
    ("width", "Width"),
    ("height", "Height"),
    ("preset", "This name"),
];

// ── Private helpers ───────────────────────
fn ask_folder(tx: &mut Tx) {
    folders::pick(tx, "Choose a folder for these screenshots", set_folder);
}

fn folder(s: &App, look: &Look, preset: &Preset) -> El {
    let small = px(look, "--iro-space-2");
    let own = !preset.folder.as_os_str().is_empty();
    let kinds = [USUAL_FOLDER, OWN_FOLDER].map(|kind| SegmentedOption::new(kind, kind));
    let which = Segmented::new("preset-which-folder", &kinds, if own { OWN_FOLDER } else { USUAL_FOLDER });
    let which = which.size(SegmentedSize::Sm).label("Folder").on_pick(|s: &mut App, picked: &str| {
        if picked == USUAL_FOLDER {
            set_folder(s, PathBuf::new());
        } else {
            // It can't open Windows' picker itself, so that's done at the next poll.
            s.act = Some(Box::new(|_, tx| ask_folder(tx)));
        }
    });
    let path = words(look, format::path(&s.settings.placed(preset).folder), "--iro-text-sm", "--iro-fg");
    let change = Button::new("Change").key("preset-folder").size(Size::Sm).icon(&icons::FOLDER_EDIT);
    let change = own.then(|| change.on_press(|_: &mut App, tx: &mut Tx| ask_folder(tx)).build(look));
    // As high with the button as without, so nothing under it moves.
    let line = row().w_full().min_h(px(look, "--iro-control-sm")).gap(small).items_center();
    let line = line.child(col().grow(1.0).min_w(0.0).child(path.wrap_anywhere())).children(change);
    col().w_full().gap(small).child(row().w_full().child(which.build(look))).child(line)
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

/// What the pattern makes of a screenshot, or what's wrong with it.
fn example(s: &App, look: &Look, preset: &Preset) -> El {
    let line = |line: String, tone: &str| words(look, line, "--iro-text-sm", tone).wrap_anywhere();
    let shape = col().w_full().gap(2.0).px(px(look, "--iro-space-3")).py(px(look, "--iro-space-2"));
    let shape = shape.radius(px(look, "--iro-radius-md")).fill(color(look, "--iro-sunken"));
    match names::problem(&s.presets.pattern.text) {
        Some(why) => shape.child(line(why, "--iro-danger").role("alert")),
        None => {
            let label = words(look, "Example", "--iro-text-xs", "--iro-fg-2");
            shape.child(label).child(line(preview(s, preset), "--iro-fg").selectable(true))
        }
    }
}

fn file_name(s: &App, look: &Look, preset: &Preset) -> El {
    let small = px(look, "--iro-space-2");
    let wrong = names::problem(&s.presets.pattern.text).is_some();
    let field = TextField::new("preset-pattern", &s.presets.pattern).label("File name").mono(true);
    let field = field.invalid(wrong).on_edit(|s: &mut App| &mut s.presets.pattern).build(look).w_full();
    let all = s.presets.all_fields;
    let (label, chevron) = if all { ("Less", &icons::CHEVRON_UP) } else { ("More", &icons::CHEVRON_DOWN) };
    let more = Button::new(label).key("more-fields").size(Size::Sm).variant(Variant::Ghost).icon_end(chevron);
    let more = more.on_press(|s: &mut App| s.presets.all_fields = !s.presets.all_fields).build(look);
    let line = || row().w_full().flex_wrap().gap(small).items_center();
    let add = words(look, "Add", "--iro-text-sm", "--iro-fg-2");
    let rest = all.then(|| {
        let slash = hint(look, "Type a / to make a subfolder.");
        col().w_full().pt(small).gap(small).child(line().children(chips(look, &REST))).child(slash)
    });
    let fields = col().w_full().role("group").label("Add to the name");
    let fields = fields.child(line().child(add).children(chips(look, &USUAL)).child(more));
    let fields = fields.child(motion::fold(look, "rest-of-fields", rest));
    col().w_full().gap(small).child(field).child(example(s, look, preset)).child(fields)
}

fn file_type(look: &Look, preset: &Preset) -> El {
    let formats = Format::ALL.map(|format| SegmentedOption::new(format.name(), format.name()));
    let format =
        Segmented::new("preset-format", &formats, preset.format.name()).size(SegmentedSize::Sm).label("File type");
    let format = format.on_pick(|s: &mut App, picked: &str| {
        if let Some(format) = Format::ALL.into_iter().find(|format| format.name() == picked) {
            change(s, |preset| preset.format = format);
        }
    });
    // Beside the formats, in room of one height, so the dialog keeps its own.
    let (key, beside) = if preset.format.has_quality() {
        let slider =
            Slider::new("preset-quality", f32::from(preset.quality)).range(1.0, 100.0).step(1.0).label("Quality");
        let slider =
            slider.on_change(|s: &mut App, quality: f32| change(s, |preset| preset.quality = quality.round() as u8));
        ("quality", slider.build(look))
    } else {
        ("exact", hint(look, "Keeps every pixel. Larger files."))
    };
    let beside = motion::swap(look, key, beside.w_full());
    let beside = col().grow(1.0).min_w(0.0).min_h(px(look, "--iro-space-6") * 1.5).justify_center().child(beside);
    row().w_full().gap(px(look, "--iro-space-4")).items_center().child(format.build(look)).child(beside)
}

fn form(s: &App, look: &Look, preset: &Preset) -> El {
    let field =
        |label: &str, control: El| Field::new(label).build(look, &["iro-input"], |_, _| control.w_full()).w_full();
    let name = TextField::new("preset-name", &s.presets.name).label("Name").on_edit(|s: &mut App| &mut s.presets.name);
    let parts = [
        field("Name", name.build(look)),
        field("Folder", folder(s, look, preset)),
        field("File name", file_name(s, look, preset)),
        field("File type", file_type(look, preset)),
    ];
    col().w_full().gap(px(look, "--iro-space-5")).children(parts)
}

// ── Public API ────────────────────────────
/// The dialog of the preset that's being changed.
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(preset) = open(s) else { return };
    let height = (s.room.height() - AROUND).max(120.0);
    let body = col().mx(-RING).my(-RING).max_h(height).scroll(ScrollSpec::default()).key("preset-form");
    // In a low window it says that there's more under it.
    let body = body.scroll_edge_fade(px(look, "--iro-space-6"));
    let body = col().w_full().child(body.child(form(s, look, preset).px(RING).py(RING)));
    let away = Button::new("Remove").key("remove-preset").variant(Variant::Ghost).icon(&icons::TRASH);
    let away = away.disabled(s.settings.presets.len() < 2).on_press(remove);
    let done = Button::new("Done").key("preset-done").variant(Variant::Primary);
    let done = done.on_press(|s: &mut App| s.presets.editing = None);
    let footer = move |c: &Rc<Computed>| {
        row().w_full().items_center().child(away.build(c)).child(el().grow(1.0)).child(done.build(c))
    };
    let dialog = Dialog::new("edit-preset", true).title(format!("Save to {}", preset.name)).width(WIDTH);
    let dialog = dialog.body(|_| body).footer(footer);
    dialog.on_close(|s: &mut App| s.presets.editing = None).build(look, layer);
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
