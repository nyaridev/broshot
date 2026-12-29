//! Tile: a screenshot in a grid: its picture is a button, under it its name and when it was taken, and its right-click menu.

// ── Imports ───────────────────────────────
use broshot_core::catalog::{Entry, State};
use iro_ui::rune::{El, Tx, col, el};
use iro_ui::style::Look;
use iro_ui::{Badge, MenuAction, MenuEntry, headless, icons, tooltip};

use crate::app::App;
use crate::parts::menu::{Menu, with_menu};
use crate::theme::{color, px, words};
use crate::{editor, folders, format, library, motion, viewer};

// ── Constants ─────────────────────────────
const OPEN: &str = "Open";
const EDIT: &str = "Edit";
const COPY: &str = "Copy picture";
const COPY_TEXT: &str = "Copy text";
const REVEAL: &str = "Show in its folder";
const DELETE: &str = "Delete";

// ── Private helpers ───────────────────────
pub fn menu(entry: &Entry) -> Menu {
    let read = entry.state == State::Read;
    let act = |name: &str, icon| MenuEntry::Action(MenuAction::new(name).icon(icon));
    let entries = vec![
        act(OPEN, &icons::EXTERNAL_LINK),
        act(EDIT, &icons::PENCIL),
        MenuEntry::Separator,
        act(COPY, &icons::COPY),
        MenuEntry::Action(MenuAction::new(COPY_TEXT).icon(&icons::TYPE).disabled(!read)),
        act(REVEAL, &icons::FOLDER_OPEN),
        MenuEntry::Separator,
        MenuEntry::Action(MenuAction::new(DELETE).icon(&icons::TRASH).danger(true)),
    ];
    let (id, path) = (entry.id, entry.path.clone());
    Menu::new(entries, move |s, picked, tx| match picked {
        OPEN => viewer::open(s, id),
        EDIT => editor::open_file(s, path.clone()),
        COPY => library::copy_picture(s, path.clone()),
        COPY_TEXT => library::copy_text(s, id, tx),
        REVEAL => folders::reveal(s, path.clone(), tx),
        _ => s.library.deleting = Some(id),
    })
}

// ── Public API ────────────────────────────
/// What a screenshot is called: the title of its window, or its app, or its file.
pub fn name(entry: &Entry) -> String {
    let file = || entry.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    [&entry.title, &entry.app].into_iter().find(|name| !name.is_empty()).cloned().unwrap_or_else(file)
}

/// The tile; `open` is what a press on its picture does.
pub fn build(s: &App, look: &Look, entry: &Entry, open: fn(&mut App, i64)) -> El {
    let space = |n: u8| px(look, &format!("--iro-space-{n}"));
    let (id, name) = (entry.id, name(entry));
    let radius = px(look, "--iro-radius-lg");
    let picture = el().w_full().radius(radius).hover_group().focus_ring(2.0, 2.0, color(look, "--iro-focus"));
    // Over the picture, or a white one would have no end on a white page.
    let edge = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius).inert();
    let edge = edge.border(1.0, color(look, "--iro-line")).key("edge");
    let over = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius).inert();
    let (fast, calm) = (motion::curve(look, "--iro-dur-fast"), motion::curve(look, "--iro-dur"));
    let over = over.border(1.0, color(look, "--iro-fg-4")).group_opacity(0.0, 1.0).group_motion(fast, calm);
    // Broshot tries again by itself once; after that it's the user's to ask.
    let failed = (entry.state == State::Failed).then(|| {
        let badge = Badge::new("Not read").icon(&icons::ALERT_TRIANGLE).build(look);
        el().pin(Some(space(2)), None, None, Some(space(2))).child(badge).inert()
    });
    let picture = picture.child(s.pictures.small(entry, look).w_full()).child(edge).child(over).children(failed);
    let press = headless::Button::new(picture.key(format!("open-{id}"))).label(format!("Open {name}"));
    let press = press.on_press(move |s: &mut App, _: &mut Tx| open(s, id)).build();
    let label = words(look, name, "--iro-text-sm", "--iro-fg").truncate();
    let facts = [entry.app.clone(), format::when(entry.taken)];
    let facts = facts.into_iter().filter(|fact| !fact.is_empty()).collect::<Vec<_>>().join(" · ");
    let facts = words(look, facts, "--iro-text-xs", "--iro-fg-3").truncate();
    let label = tooltip(label, format::path(&entry.path));
    let text = col().w_full().min_w(0.0).gap(space(1) / 2.0).child(label).child(facts);
    let tile = col().w_full().min_w(0.0).gap(space(2)).role("listitem").child(press).child(text);
    with_menu(tile, format!("tile-{id}"), move |s| s.library.entry(id).map(menu))
}
