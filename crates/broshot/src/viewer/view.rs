//! View: the open screenshot with its bar over it, and beside it what's known of it.

// ── Imports ───────────────────────────────
use broshot_core::catalog::{Entry, State as Standing};
use broshot_core::mirage::Reading;
use iro_ui::rune::{El, Icon, ScrollSpec, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, Chip, ChipSize, EmptyState, IconButton, IconSize, SectionTitle, Size, Spinner, TextField, Variant, icons,
};

use super::{Shows, State, add_tag, close, is_reading, layer, place, read_again, remove_tag, step};
use crate::app::App;
use crate::parts::{fields, tile};
use crate::shell::center;
use crate::theme::{color, px, title, words};
use crate::{editor, folders, format, library, motion};

// ── Constants ─────────────────────────────
/// The width of what's beside the picture, in points.
const SIDE: f32 = 280.0;

// ── Private helpers ───────────────────────
fn button(icon: &'static Icon, label: &str) -> IconButton {
    IconButton::new(icon, label).size(IconSize::Md).key(format!("viewer-{}", label.to_lowercase().replace(' ', "-")))
}

fn bar(s: &App, look: &Look, viewer: &State, entry: &Entry) -> El {
    let gap = px(look, "--iro-space-2");
    let place = place(s, viewer.id);
    let (first, last) = place.map_or((true, true), |(at, count)| (at == 0, at + 1 == count));
    let at = place.map(|(at, count)| words(look, format!("{} of {count}", at + 1), "--iro-text-sm", "--iro-fg-3"));
    let (id, path) = (viewer.id, entry.path.clone());
    let objects = viewer.reading.as_ref().is_some_and(|reading| !reading.objects.is_empty());
    let text = viewer.reading.as_ref().is_some_and(|reading| !reading.lines.is_empty());
    let boxes = Button::new("Objects").key("boxes").size(Size::Sm).icon(&icons::SHAPES).pressed(viewer.boxes);
    let boxes = boxes.disabled(!objects).on_press(|s: &mut App| {
        if let Some(viewer) = &mut s.viewer {
            viewer.boxes = !viewer.boxes;
        }
    });
    let copy_text = Button::new("Copy text").key("copy-text").size(Size::Sm).icon(&icons::TYPE);
    let copy_text = copy_text.disabled(!text && !is_reading(s, id));
    let copy_text = copy_text.on_press(move |s: &mut App, tx: &mut Tx| library::copy_text(s, id, tx));
    let (own, shown, edited) = (path.clone(), path.clone(), path);
    let copy = Button::new("Copy picture").key("copy-picture").size(Size::Sm).icon(&icons::COPY);
    let copy = copy.on_press(move |s: &mut App| library::copy_picture(s, own.clone()));
    let edit = Button::new("Edit").key("edit").size(Size::Sm).variant(Variant::Primary).icon(&icons::PENCIL);
    let edit = edit.on_press(move |s: &mut App| editor::open_file(s, edited.clone()));
    let reveal = button(&icons::FOLDER_OPEN, "Show in its folder");
    let reveal = reveal.on_press(move |s: &mut App, tx: &mut Tx| folders::reveal(s, shown.clone(), tx));
    let trash = button(&icons::TRASH, "Delete").on_press(move |s: &mut App| s.library.deleting = Some(id));
    row()
        .w_full()
        .flex_wrap()
        .gap(gap)
        .items_center()
        .child(button(&icons::ARROW_LEFT, "Back to the library").on_press(close).build(look))
        .child(button(&icons::CHEVRON_LEFT, "Previous").disabled(first).on_press(|s: &mut App| step(s, -1)).build(look))
        .child(button(&icons::CHEVRON_RIGHT, "Next").disabled(last).on_press(|s: &mut App| step(s, 1)).build(look))
        .children(at)
        .child(el().grow(1.0))
        .children([boxes.build(look), copy_text.build(look), copy.build(look), edit.build(look)])
        .children([reveal.build(look), trash.build(look)])
}

/// The picture as large as it fits, with its text and boxes over it.
fn picture(look: &Look, viewer: &State, entry: &Entry) -> El {
    let image = match &viewer.shows {
        Shows::Loading => return center(look, Spinner::new().build(look)),
        Shows::Failed(why) => {
            let empty = EmptyState::new("This screenshot can't be shown").icon(&icons::IMAGE_OFF).text(why.as_str());
            return center(look, empty.build(look));
        }
        Shows::Picture(image) => image,
    };
    let size = (entry.width.max(1), entry.height.max(1));
    let shown = el().w_full().h_full().pixels_fit(image.pixels(), iro_ui::rune::SurfaceFit::Fit).role("img");
    let mut sheet = el().w_full().h_full().child(shown.label(tile::name(entry)));
    if let Some(reading) = &viewer.reading {
        if viewer.boxes {
            let lit = |at| viewer.lit == Some(at);
            let boxes = reading.objects.iter().enumerate();
            let boxes = boxes.map(|(at, object)| layer::boxed(look, object, size, lit(at)).key(format!("box-{at}")));
            sheet = sheet.children(boxes);
        }
        if viewer.partial || viewer.marked.is_some() {
            sheet = sheet.children(reading.lines.iter().map(|line| layer::marked(look, line, size)));
        }
        let text = layer::over(&layer::words(&reading.lines, size));
        sheet = sheet.child(text.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)));
    }
    let line = color(look, "--iro-line");
    // Never larger than it is: a small area would only get blurry.
    let sheet = sheet.aspect_fit(size.0 as f32 / size.1 as f32).max_w(size.0 as f32).max_h(size.1 as f32);
    let sheet = sheet.selection_group(true).outline(1.0, 0.0, line).key("sheet");
    col().grow(1.0).min_w(0.0).min_h(0.0).h_full().items_center().justify_center().child(sheet)
}

fn section(look: &Look, icon: &'static Icon, name: &str, inside: Vec<El>) -> El {
    let title = SectionTitle::new(name).icon(icon).build(look);
    col().w_full().gap(px(look, "--iro-space-2")).child(title).children(inside).key(format!("section-{name}"))
}

fn about(look: &Look, entry: &Entry) -> El {
    let fact = |text: String| words(look, text, "--iro-text-sm", "--iro-fg-2").wrap_anywhere().selectable(true);
    let size = format!("{} × {} · {}", entry.width, entry.height, format::bytes(entry.bytes));
    let file = entry.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let facts = [entry.app.clone(), format::when(entry.taken), size, file];
    let facts = facts.into_iter().filter(|text| !text.is_empty()).map(fact);
    let small = px(look, "--iro-space-1");
    let name = title(look, tile::name(entry)).wrap_anywhere().max_lines(3).selectable(true);
    col().w_full().gap(small).child(name).children(facts)
}

fn tags(look: &Look, viewer: &State, entry: &Entry) -> El {
    let gap = px(look, "--iro-space-2");
    let chips = entry.tags.iter().map(|tag| {
        let own = tag.clone();
        let chip = Chip::new(tag.as_str()).key(format!("tag-{tag}")).size(ChipSize::Sm);
        chip.on_remove(format!("Remove {tag}"), move |s: &mut App| remove_tag(s, own.clone())).build(look)
    });
    let chips = (!entry.tags.is_empty()).then(|| row().w_full().flex_wrap().gap(gap).children(chips).key("tags"));
    let field = TextField::new("new-tag", &viewer.tag).label("New tag").placeholder("Add a tag").size(Size::Sm);
    let field = field.on_edit(|s: &mut App| &mut s.viewer.as_mut().expect("the viewer is open").tag);
    let field = fields::on_enter(field.build(look), add_tag);
    section(look, &icons::TAGS, "Tags", chips.into_iter().chain([field.w_full()]).collect())
}

/// What Mirage said of it, or how far it is. While it reads each thing comes as soon as it's known, under what's there.
fn read(s: &App, look: &Look, viewer: &State, entry: &Entry) -> El {
    let small = |text: &str, tone: &str| words(look, text, "--iro-text-sm", tone).wrap();
    let again = |label: &str| {
        Button::new(label).key("read-again").size(Size::Sm).icon(&icons::REFRESH).on_press(read_again).build(look)
    };
    let (reads, nothing) = (is_reading(s, viewer.id), Reading::default());
    let known = viewer.reading.as_deref().filter(|_| reads || !viewer.partial);
    let Some(reading) = known.or(reads.then_some(&nothing)) else {
        let (line, button) = match entry.state {
            _ if !s.settings.mirage.on => ("Mirage is off. Turn it on in Settings.", None),
            Standing::Failed => ("Mirage couldn't read this screenshot.", Some(again("Read again"))),
            _ => ("Mirage hasn't read this screenshot yet.", Some(again("Read it"))),
        };
        let inside = [small(line, "--iro-fg-2")].into_iter().chain(button).collect();
        return section(look, &icons::SPARKLES, "Mirage", inside);
    };
    // Each brings its own room, so nothing moves for one that isn't there.
    let part = |name: &str, inside: Option<El>| {
        let inside = inside.map(|inside| col().w_full().pb(px(look, "--iro-space-5")).child(inside));
        motion::fold(look, format!("part-{name}"), inside)
    };
    let objects = (!reading.objects.is_empty()).then(|| {
        let named = reading.objects.iter().enumerate().map(|(at, object)| {
            let chip = Chip::new(object.name.as_str()).key(format!("object-{at}")).size(ChipSize::Sm);
            let lit = viewer.boxes && viewer.lit == Some(at);
            chip.selected(lit).on_press(move |s: &mut App| {
                if let Some(viewer) = &mut s.viewer {
                    (viewer.lit, viewer.boxes) = (if lit { None } else { Some(at) }, true);
                }
            })
        });
        let chips = row().w_full().flex_wrap().gap(px(look, "--iro-space-2"));
        section(look, &icons::SHAPES, "Objects", vec![chips.children(named.map(|chip| chip.build(look)))])
    });
    let mut said = Vec::new();
    if !reading.description.is_empty() {
        said.push(small(&reading.description, "--iro-fg").selectable(true).key("description"));
    }
    if !reading.scene.is_empty() {
        said.push(small(&reading.scene, "--iro-fg-2").selectable(true).key("scene"));
    }
    if reading.lines.is_empty() && !reads {
        said.push(small("No text found.", "--iro-fg-3").key("no-text"));
    }
    let said = (!said.is_empty()).then(|| {
        let small = px(look, "--iro-space-2");
        col().w_full().gap(small).pb(small).children(said)
    });
    // The sign that there's more to come is where the button will be, and as high.
    let (key, end) = if reads {
        let line = row().gap(px(look, "--iro-space-2")).items_center().child(Spinner::new().build(look));
        ("reads", line.child(small("Still reading", "--iro-fg-2")).role("status"))
    } else {
        ("again", row().child(again("Read again")))
    };
    let end = motion::swap(look, key, end.min_h(px(look, "--iro-control-sm")));
    let mirage = col().w_full().child(motion::fold(look, "said", said)).child(end);
    let mirage = section(look, &icons::SPARKLES, "Mirage", vec![mirage]);
    let text = (!reading.lines.is_empty()).then(|| {
        let line = |line: &broshot_core::mirage::Line| {
            let words = words(look, line.text.as_str(), "--iro-text-sm", "--iro-fg-2").wrap_anywhere();
            motion::line(look, format!("line-{}", layer::key(line)), words.w_full().selectable(true))
        };
        let lines = col().w_full().selection_group(true).children(reading.lines.iter().map(line));
        section(look, &icons::TYPE, "Text", vec![lines.key("lines")])
    });
    let parts = [part("objects", objects), part("mirage", Some(mirage)), part("text", text)];
    col().w_full().children(parts)
}

// ── Public API ────────────────────────────
/// The open screenshot; none while the library shows.
pub fn view(s: &App, look: &Look) -> Option<El> {
    let viewer = s.viewer.as_ref()?;
    let gap = px(look, "--iro-space-4");
    let Some(entry) = s.library.entry(viewer.id) else {
        // The library is still being read.
        return Some(center(look, Spinner::new().build(look)));
    };
    let parts = [about(look, entry), tags(look, viewer, entry), read(s, look, viewer, entry)];
    // Another screenshot is another page: nothing of the one before unfolds or fades on it.
    let side =
        col().w_full().gap(px(look, "--iro-space-5")).pr(gap).children(parts).key(format!("about-{}", viewer.id));
    let side =
        col().w(SIDE).min_w(SIDE).h_full().min_h(0.0).scroll(ScrollSpec::default()).key("viewer-side").child(side);
    let main = row().w_full().grow(1.0).min_h(0.0).gap(gap).child(picture(look, viewer, entry)).child(side);
    let bar = bar(s, look, viewer, entry).pr(gap);
    let page = col().w_full().grow(1.0).min_h(0.0).gap(px(look, "--iro-space-3")).pl(gap).pt(px(look, "--iro-space-2"));
    Some(page.child(bar).child(main.pb(gap)))
}
