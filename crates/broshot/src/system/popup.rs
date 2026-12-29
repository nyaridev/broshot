//! Popup: a menu in a small window of its own at the pointer, in the app's own look: the tray icon's, and the one that asks
//! where to save. It takes the keys while it's open, and a click anywhere else closes it.

// ── Imports ───────────────────────────────
use iro_ui::paint::{Looks, decorate, font, ink};
use iro_ui::rune::{
    ContentSizing, Cx, El, Icon, KeyPolicy, OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec,
    PointerEdgePolicy, col, row, text,
};
use iro_ui::style::Look;
use iro_ui::{Glyph, Node, headless};

use crate::capture::Kind;
use crate::parts::kinds;

// ── Constants ─────────────────────────────
/// The clear room around the menu, for its shadow.
pub const ROOM: f32 = 24.0;

// ── Types ─────────────────────────────────
/// A row, or a line between two groups.
pub enum Row {
    Act(&'static Icon, String),
    /// One that takes a screenshot.
    Take(Kind),
    Line,
}

impl Row {
    /// What it says; nothing for a line.
    pub fn label(&self) -> &str {
        match self {
            Row::Act(_, label) => label,
            Row::Take(kind) => kind.name(),
            Row::Line => "",
        }
    }
}

// ── Private helpers ───────────────────────
/// One row as iro-ui's Menu draws it.
fn draw(list: &Looks, row_of: &Row) -> El {
    if matches!(row_of, Row::Line) {
        return decorate(col(), &list.part(Node::new(&["div", "iro-popup-separator"])));
    }
    let node = |lit| Node::new(&["div", "iro-option"]).flag("data-highlighted", lit);
    let look = list.part(node(false));
    let lead = look.part(Node::new(&["span", "iro-option-slot", "iro-option-lead"]));
    let words = look.part(Node::new(&["span", "iro-option-label"]));
    let icon = match row_of {
        Row::Act(icon, _) => Glyph::new(icon).size(16.0).build(&lead.rest),
        Row::Take(kind) => kinds::glyph(&lead.rest, *kind, 16.0),
        Row::Line => col(),
    };
    decorate(row(), &look)
        .focus_highlight(ink(&list.part(node(true)).rest, "background-color"))
        .child(decorate(row(), &lead).child(icon))
        .child(
            decorate(row(), &words)
                .child(text(row_of.label()).font(font(&words.rest)).color(ink(&words.rest, "color"))),
        )
}

// ── Public API ────────────────────────────
/// The menu, whose list has the key `list`; `choose` hears which row was picked.
// shortcut: iro-ui's Menu only opens inside the window its trigger is in, so this one is drawn here from the same nodes;
// use it once it can fill a window.
pub fn menu<S: 'static>(
    look: &Look,
    list_key: &'static str,
    label: &str,
    rows: Vec<Row>,
    choose: fn(&mut S, usize),
) -> El {
    let popup = Node::new(&["div", "iro-popup", "iro-popup-list", "iro-menu"]);
    let list = Looks::of(look.root(), popup);
    let items: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| headless::MenuItem::new(i.to_string(), row.label()).disabled(matches!(row, Row::Line)))
        .collect();
    let menu = headless::Menu::new(list_key)
        .label(label)
        .container(decorate(col(), &list).focusable(true).no_focus_ring().hit())
        .items(items)
        .on_choose(move |s: &mut S, index, _| choose(s, index))
        .render_item(move |item| draw(&list, &rows[item.index]))
        .build();
    col().padding(ROOM).child(menu)
}

/// The menu's window. Rune opens it as large as what it showed last, so rows that change need `OverlayHandle::resize`.
pub fn window<S: 'static>(
    name: &'static str,
    size: (f32, f32),
    view: fn(&S, &mut Cx<S>) -> El,
    prewarm: bool,
) -> OverlaySpec<S> {
    let options = OverlayOptions {
        // The menu's corner, not its shadow's, is at the pointer, on the side with room.
        placement: Some(OverlayPlacement::AtPointer { offset: (-ROOM, -ROOM) }),
        keys: KeyPolicy::OnDemand,
        input: OverlayInput::Regions,
        prewarm,
        ..OverlayOptions::default()
    };
    OverlaySpec::new(name, size, view).options(options).pointer_edge(PointerEdgePolicy::Flip).sizing(ContentSizing::Fit)
}
