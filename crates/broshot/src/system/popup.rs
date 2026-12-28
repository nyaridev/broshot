//! Popup: a menu in a small window of its own at the pointer, in the app's own look: the tray icon's, and the one that asks
//! for a preset. It takes the keys while it's open, and a click anywhere else closes it.

// ── Imports ───────────────────────────────
use iro_ui::paint::{Looks, decorate, font, ink};
use iro_ui::rune::{
    ContentSizing, Cx, El, Icon, KeyPolicy, OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec,
    PointerEdgePolicy, col, row, text,
};
use iro_ui::style::Look;
use iro_ui::{Glyph, Node, headless};

// ── Constants ─────────────────────────────
/// The clear room around the menu, for its shadow.
pub const ROOM: f32 = 24.0;

// ── Types ─────────────────────────────────
/// A row, or a line between two groups.
pub enum Row {
    Act(&'static Icon, String),
    Line,
}

// ── Private helpers ───────────────────────
/// One row as iro-ui's Menu draws it.
fn draw(list: &Looks, row_of: &Row) -> El {
    let Row::Act(icon, label) = row_of else {
        return decorate(col(), &list.part(Node::new(&["div", "iro-popup-separator"])));
    };
    let node = |lit| Node::new(&["div", "iro-option"]).flag("data-highlighted", lit);
    let look = list.part(node(false));
    let lead = look.part(Node::new(&["span", "iro-option-slot", "iro-option-lead"]));
    let words = look.part(Node::new(&["span", "iro-option-label"]));
    decorate(row(), &look)
        .focus_highlight(ink(&list.part(node(true)).rest, "background-color"))
        .child(decorate(row(), &lead).child(Glyph::new(icon).size(16.0).build(&lead.rest)))
        .child(
            decorate(row(), &words)
                .child(text(label.as_str()).font(font(&words.rest)).color(ink(&words.rest, "color"))),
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
        .map(|(i, row)| match row {
            Row::Act(_, label) => headless::MenuItem::new(i.to_string(), label.as_str()),
            Row::Line => headless::MenuItem::new(i.to_string(), "").disabled(true),
        })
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
