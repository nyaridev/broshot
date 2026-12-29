//! View: the editor in the page's place: its tools over the picture, and the question before unsaved marks are left.

// ── Imports ───────────────────────────────
use broshot_core::Area;
use broshot_core::shapes::Shape;
use iro_ui::rune::{Color, Cursor, Drag, El, Icon, SurfaceFit, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, Checkbox, CropBox, CropRect, EmptyState, IconButton, IconSize, Segmented, SegmentedOption, SegmentedSize,
    Size, Spinner, TextField, Variant, icons,
};

use super::{SIZES, State, TYPING, Tool, copy, leave, save, with};
use crate::app::App;
use crate::parts::fields;
use crate::parts::swatches::swatches;
use crate::shell::{Confirm, center};
use crate::theme::{color, mark as mark_color, px, words};

// ── Constants ─────────────────────────────
const TOOLS: [(Tool, &str, &Icon); 7] = [
    (Tool::Move, "Move", &icons::CURSOR),
    (Tool::Crop, "Crop", &icons::CROP),
    (Tool::Arrow, "Arrow", &icons::ARROW_UP_RIGHT),
    (Tool::Shape, "Shape", &icons::SHAPES),
    (Tool::Draw, "Draw", &icons::PENCIL),
    (Tool::Text, "Text", &icons::TYPE),
    (Tool::Blur, "Blur", &icons::DROPLETS),
];
const SHAPES: [(Shape, &str, &Icon); 5] = [
    (Shape::Box, "Box", &icons::SQUARE),
    (Shape::Circle, "Circle", &icons::CIRCLE),
    (Shape::Triangle, "Triangle", &icons::TRIANGLE),
    (Shape::Diamond, "Diamond", &icons::DIAMOND),
    (Shape::Line, "Line", &icons::MINUS),
];
/// Under this width of the window, in points, the tools show without their names.
const NARROW: f32 = 900.0;
/// How dark it is around what a crop keeps.
const OUTSIDE: f32 = 0.6;

// ── Private helpers ───────────────────────
/// What the picked tool does, for those without a color and a size.
fn hint(tool: Tool) -> &'static str {
    match tool {
        Tool::Move => "Press a mark to move it. Delete takes it away.",
        Tool::Crop => "Drag the edges to keep only a part.",
        Tool::Blur => "Drag over what nobody should read. It can't be brought back from the saved picture.",
        Tool::Arrow | Tool::Shape | Tool::Draw | Tool::Text => "",
    }
}

/// How what's drawn next looks: its shape, color and thickness, and whether it's filled and see-through.
fn looks(look: &Look, editor: &State, narrow: bool) -> Vec<El> {
    let shape = (editor.tool == Tool::Shape).then(|| {
        let shapes = SHAPES.map(|(_, name, icon)| SegmentedOption::icon_only(name, icon, name));
        let now = SHAPES.iter().find(|(shape, ..)| *shape == editor.shape).map_or("", |(_, name, _)| name);
        let shapes = Segmented::new("shapes", &shapes, now).size(SegmentedSize::Sm).label("Shape");
        let shapes = shapes.on_pick(|s: &mut App, picked: &str| {
            if let Some((shape, ..)) = SHAPES.iter().find(|(_, name, _)| *name == picked) {
                with(s, |editor| editor.shape = *shape);
            }
        });
        shapes.build(look)
    });
    let colors = swatches(look, "Color", Some(editor.color), |s, at| with(s, |editor| editor.color = at)).key("colors");
    let closed = editor.tool == Tool::Shape && editor.shape.closed();
    let sizes = SIZES.map(|(name, _)| SegmentedOption::new(name, if narrow { &name[..1] } else { name }));
    let sizes = Segmented::new("sizes", &sizes, SIZES[editor.size].0).size(SegmentedSize::Sm).label("Size");
    // A filled shape has no line to be thick.
    let sizes = sizes.disabled(closed && editor.filled).on_pick(|s: &mut App, picked: &str| {
        if let Some(at) = SIZES.iter().position(|(name, _)| *name == picked) {
            with(s, |editor| editor.size = at);
        }
    });
    let filled = closed.then(|| {
        let filled = Checkbox::new(editor.filled).key("filled").label("Filled");
        filled.on_toggle(|s: &mut App| with(s, |editor| editor.filled = !editor.filled)).build(look)
    });
    let clear = (editor.tool != Tool::Text).then(|| {
        let clear = Checkbox::new(editor.clear).key("see-through").label("See-through");
        clear.on_toggle(|s: &mut App| with(s, |editor| editor.clear = !editor.clear)).build(look)
    });
    shape.into_iter().chain([colors, sizes.build(look)]).chain(filled).chain(clear).collect()
}

fn bar(look: &Look, editor: &State, narrow: bool) -> El {
    let gap = px(look, if narrow { "--iro-space-2" } else { "--iro-space-3" });
    let icon = |icon: &'static Icon, label: &str| {
        IconButton::new(icon, label).size(IconSize::Md).key(format!("editor-{}", label.to_lowercase()))
    };
    let tools = TOOLS.map(|(_, name, icon)| {
        if narrow { SegmentedOption::icon_only(name, icon, name) } else { SegmentedOption::new(name, name).icon(icon) }
    });
    let now = TOOLS.iter().find(|(tool, ..)| *tool == editor.tool).map_or("", |(_, name, _)| name);
    let tools = Segmented::new("tools", &tools, now).size(SegmentedSize::Sm).label("Tool");
    let tools = tools.on_pick(|s: &mut App, picked: &str| {
        if let Some((tool, ..)) = TOOLS.iter().find(|(_, name, _)| *name == picked) {
            with(s, |editor| editor.pick(*tool));
        }
    });
    // The line under the tools is always there, or the picture would jump with every other tool.
    let more = row().w_full().h(px(look, "--iro-space-6") + px(look, "--iro-space-1")).gap(gap).items_center();
    let more = if hint(editor.tool).is_empty() {
        more.children(looks(look, editor, narrow))
    } else {
        more.child(words(look, hint(editor.tool), "--iro-text-sm", "--iro-fg-2").truncate().key("hint"))
    };
    let back = icon(&icons::ARROW_LEFT, "Close the editor").on_press(leave).build(look);
    let undo =
        icon(&icons::UNDO, "Undo").disabled(!editor.history.can_undo()).on_press(|s: &mut App| with(s, State::undo));
    let redo =
        icon(&icons::REDO, "Redo").disabled(!editor.history.can_redo()).on_press(|s: &mut App| with(s, State::redo));
    let line = row().w_full().gap(px(look, "--iro-space-2")).items_center();
    let line = line
        .child(back)
        .child(tools.build(look))
        .child(el().grow(1.0))
        .child(undo.build(look))
        .child(redo.build(look))
        .children(ends(look, editor));
    col().w_full().gap(px(look, "--iro-space-2")).child(line).child(more).key("bar")
}

/// What's done with the picture at the end.
fn ends(look: &Look, editor: &State) -> Vec<El> {
    let ready = editor.shot.is_some() && !editor.saving;
    let button = |label: &str, key: &str| Button::new(label).key(key.to_string()).size(Size::Sm).disabled(!ready);
    let copies = button("Copy", "copy-edited").icon(&icons::COPY).on_press(copy).build(look);
    if editor.path.is_none() {
        let keep = button("Save", "save-new").variant(Variant::Primary);
        return vec![copies, keep.on_press(|s: &mut App, tx: &mut Tx| save(s, false, tx)).build(look)];
    }
    let changed = editor.unsaved();
    let replace = button("Replace original", "replace").disabled(!ready || !changed);
    let replace = replace.on_press(|s: &mut App, tx: &mut Tx| save(s, true, tx));
    let keep = button("Save a copy", "save-copy").variant(Variant::Primary).disabled(!ready || !changed);
    let keep = keep.loading(editor.saving).on_press(|s: &mut App, tx: &mut Tx| save(s, false, tx));
    vec![copies, replace.build(look), keep.build(look)]
}

/// Darkens what a crop leaves out.
fn outside(crop: Area, (width, height): (f32, f32)) -> [El; 4] {
    let (left, top) = (crop.x as f32 / width, crop.y as f32 / height);
    let (right, bottom) = (1.0 - crop.right() as f32 / width, 1.0 - crop.bottom() as f32 / height);
    let dark = || el().fill(Color::BLACK.alpha(OUTSIDE)).inert();
    [
        dark().pin_frac(Some(0.0), Some(0.0), Some(0.0), Some(1.0 - top)),
        dark().pin_frac(Some(0.0), Some(1.0 - bottom), Some(0.0), Some(0.0)),
        dark().pin_frac(Some(0.0), Some(top), Some(1.0 - left), Some(bottom)),
        dark().pin_frac(Some(1.0 - right), Some(top), Some(0.0), Some(bottom)),
    ]
}

/// The picture with its marks, as large as it fits.
fn sheet(look: &Look, editor: &State) -> El {
    if let Some(why) = &editor.error {
        let empty = EmptyState::new("This screenshot can't be opened").icon(&icons::IMAGE_OFF).text(why.as_str());
        return center(look, empty.build(look));
    }
    if editor.shot.is_none() {
        return center(look, Spinner::new().build(look));
    }
    let size = (editor.original().width as f32, editor.original().height as f32);
    let shown = || el().w_full().h_full().pixels_fit(&editor.shown, SurfaceFit::Fit).role("img").label("Screenshot");
    let around = col().w_full().grow(1.0).min_h(0.0).items_center().justify_center();
    let crop = editor.history.now.crop;
    if editor.tool == Tool::Crop {
        let now = crop.map_or(CropRect::new(0.0, 0.0, size.0, size.1), |area| {
            CropRect::new(area.x as f32, area.y as f32, area.width as f32, area.height as f32)
        });
        let crop = CropBox::new("crop", shown(), [size.0, size.1], now, &editor.crop).on_change(
            |s: &mut App| &mut s.editor.as_mut().expect("the editor is open").crop,
            |s: &mut App, to: CropRect| {
                let (x, y) = (to.x.round() as i32, to.y.round() as i32);
                let (width, height) = (to.w.round().max(1.0) as u32, to.h.round().max(1.0) as u32);
                with(s, |editor| editor.crop_to(Area { x, y, width, height }));
            },
        );
        return around.child(crop.build(look).w_full().h_full());
    }
    let mut sheet = el().w_full().h_full().child(shown());
    if let Some(crop) = crop {
        sheet = sheet.children(outside(crop, size));
    }
    if let Some(mark) = editor.picked.and_then(|at| editor.history.now.marks.get(at)) {
        let [left, top, right, bottom] = mark.bounds(crate::app::fonts());
        let frame = el().border(1.5, mark_color()).radius(px(look, "--iro-radius-xs")).inert().key("picked");
        let [left, right] = [left / size.0, 1.0 - right / size.0].map(Some);
        let [top, bottom] = [top / size.1, 1.0 - bottom / size.1].map(Some);
        sheet = sheet.child(frame.pin_frac(left, top, right, bottom));
    }
    let cursor = match editor.tool {
        Tool::Move => Cursor::Default,
        Tool::Text => Cursor::Text,
        _ => Cursor::Crosshair,
    };
    let sheet =
        sheet.aspect_fit(size.0 / size.1).max_w(size.0).max_h(size.1).outline(1.0, 0.0, color(look, "--iro-line"));
    let sheet = sheet.cursor(cursor).on_drag(|s: &mut App, d: &mut Drag, tx: &mut Tx| {
        let even = tx.mods().shift;
        with(s, |editor| editor.drag(d, even));
    });
    around.child(sheet.key("editor-sheet"))
}

/// The field a text is typed in, while one is.
fn typing(look: &Look, editor: &State) -> Option<El> {
    let typing = editor.typing.as_ref()?;
    let field = TextField::new(TYPING, &typing.words).label("Text").placeholder("Type the text").size(Size::Sm);
    let field = field.on_edit(|s: &mut App| {
        // Leaving the field and closing it can come in one turn.
        let editor = s.editor.as_mut().expect("the editor is open");
        &mut editor.typing.get_or_insert_with(|| super::Typing { at: (0.0, 0.0), words: Default::default() }).words
    });
    let field = fields::on_enter(field.build(look), |s| with(s, State::end_typing)).w_full();
    let done = Button::new("Done").key("text-done").size(Size::Sm).on_press(|s: &mut App| with(s, State::end_typing));
    let line = row().w_full().gap(px(look, "--iro-space-2")).items_center();
    Some(line.child(row().grow(1.0).min_w(0.0).child(field)).child(done.build(look)).key("typing"))
}

// ── Public API ────────────────────────────
/// The open editor; none while a page shows.
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let editor = s.editor.as_ref()?;
    let gap = px(look, "--iro-space-4");
    if editor.leaving {
        let question = Confirm {
            key: "leave-editor",
            title: "Close without saving?".into(),
            description: "What you drew is lost. The original stays as it is.".into(),
            confirm: "Close",
            variant: Variant::Danger,
            busy: false,
        };
        question.build(
            look,
            layer,
            |s: &mut App| with(s, |editor| editor.leaving = false),
            |s: &mut App| s.editor = None,
        );
    }
    let page = col().w_full().grow(1.0).min_h(0.0).gap(px(look, "--iro-space-3")).px(gap).pb(gap);
    let page = page.pt(px(look, "--iro-space-2")).child(bar(look, editor, s.room.under(NARROW)));
    Some(page.children(typing(look, editor)).child(sheet(look, editor).key("editor-picture")))
}
