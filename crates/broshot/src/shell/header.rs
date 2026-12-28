//! Header: the mark and name at the left, the pages in the window's middle, Settings and the window buttons at the right.
//! It has no fill or line, and it's the title bar: its empty parts move the window, and a right click there opens the
//! window's menu in the app's own look.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, Icon, Tx, icon, row, text};
use iro_ui::style::Look;
use iro_ui::{ContextMenu, IconButton, MenuAction, MenuEntry, Tab, Tabs, TabsVariant, icons};

use super::{curtain, leaving};
use crate::app::{self, App, View};
use crate::theme::{color, face, px};

// ── Constants ─────────────────────────────
/// The header's height in points: a button and the room above and below it.
pub const HEIGHT: f32 = 48.0;
/// The app's mark, drawn in the text's color.
static MARK: Icon = Icon::svg("broshot", include_str!("../../../../assets/brand/icon.svg"));

/// The window buttons' drawings, which iro-ui's set doesn't have.
macro_rules! glyph {
    ($name:literal, $path:literal) => {
        Icon {
            name: $name,
            view: 24.0,
            body: concat!(
                "<path fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" ",
                "stroke-linejoin=\"round\" d=\"",
                $path,
                "\"/>"
            ),
        }
    };
}
static MINIMIZE: Icon = glyph!("window-minimize", "M6 12h12");
static MAXIMIZE: Icon =
    glyph!("window-maximize", "M8 6h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2Z");
static RESTORE: Icon = glyph!(
    "window-restore",
    "M7 9h6a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2ZM9 9V7a2 2 0 0 1 2-2h6a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-2"
);

// ── Private helpers ───────────────────────
/// There are pages to go to: not on the first run, and not while the editor is in their place.
fn switches(s: &App) -> bool {
    s.ready() && s.editor.is_none()
}

fn icon_of(view: View) -> &'static Icon {
    match view {
        View::Capture => &icons::CAMERA,
        View::Library => &icons::IMAGES,
        View::Presets => &icons::FOLDER_SETTINGS,
        View::Settings => &icons::SETTINGS,
    }
}

fn named(name: &str) -> Option<View> {
    View::ALL.into_iter().find(|view| view.name() == name)
}

fn brand(look: &Look) -> El {
    let font = face(
        look,
        &[("font-family", "var(--iro-font-display)"), ("font-size", "var(--iro-text-lg)"), ("font-weight", "600")],
    );
    row()
        .gap(px(look, "--iro-space-2"))
        .items_center()
        // The sibling apps' marks are this size too.
        .child(icon(&MARK, px(look, "--iro-space-4")).color(color(look, "--iro-fg")))
        .child(text("Broshot").font(font).color(color(look, "--iro-fg")))
        .key("brand")
}

/// The pages to switch between; none of them is picked in Settings.
fn pages(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let tabs = View::PAGES.map(|view| Tab::new(view.name(), view.name()).icon(icon_of(view)));
    let now = s.view.name();
    let pick = |s: &mut App, page: &str| {
        if let Some(view) = named(page) {
            app::show(s, view);
        }
    };
    Tabs::new("pages", &tabs, now).variant(TabsVariant::Nav).label("Page").on_pick(pick).build(look, layer)
}

/// One end of the header. Both take the same width, which puts what's between them in the window's middle, unless what's
/// `inside` one needs more.
fn side(inside: El) -> El {
    row().grow(1.0).flex_basis(0.0).items_center().child(inside.items_center())
}

fn window_button(look: &Look, glyph: &'static Icon, label: &str, act: fn(&mut App, &mut Tx)) -> El {
    // Out of the Tab order, as the system's own are: Rune hands the keyboard to a neighbour when a control goes, and
    // Space on Close would then end the app.
    let button = IconButton::new(glyph, label).key(format!("window-{}", label.to_lowercase())).on_press(act);
    button.build(look).focusable(false)
}

/// `bar` with the window's menu on a right click.
fn with_menu(s: &App, look: &Look, maximized: bool, bar: El, layer: &mut Vec<El>) -> El {
    let resize = if maximized {
        MenuAction::new("Restore down").icon(&RESTORE)
    } else {
        MenuAction::new("Maximize").icon(&MAXIMIZE)
    };
    let mut entries = vec![
        MenuEntry::Action(resize),
        MenuEntry::Action(MenuAction::new("Minimize").icon(&MINIMIZE)),
        MenuEntry::Separator,
    ];
    if switches(s) {
        let others = View::ALL.into_iter().filter(|view| *view != s.view);
        entries.extend(others.map(|view| MenuEntry::Action(MenuAction::new(view.name()).icon(icon_of(view)))));
        entries.push(MenuEntry::Separator);
    }
    entries.push(MenuEntry::Action(MenuAction::new("Close").icon(&icons::CLOSE).shortcut("Alt F4")));
    // Closing only hides the window then.
    if s.settings.preferences.close_to_tray {
        entries.push(MenuEntry::Action(MenuAction::new("Quit Broshot").icon(&icons::POWER)));
    }
    let choose = |s: &mut App, picked: &str| {
        let act: fn(&mut App, &mut Tx) = match picked {
            "Minimize" => curtain::minimize,
            "Close" => curtain::close,
            "Quit Broshot" => leaving::quit,
            "Maximize" | "Restore down" => |_, tx| tx.toggle_maximized(),
            page => {
                if let Some(view) = named(page) {
                    app::show(s, view);
                }
                return;
            }
        };
        s.act = Some(Box::new(act));
    };
    ContextMenu::new("header", &entries, s.window_menu, bar)
        .on_choose(|s: &mut App, at| s.window_menu = at, choose)
        .build(look, layer)
        // Tab goes past it to its buttons.
        .focusable(false)
}

// ── Public API ────────────────────────────
/// The bar across the top of the window.
pub fn header(s: &App, look: &Look, maximized: bool, layer: &mut Vec<El>) -> El {
    // The buttons sit as far from the window's right edge as from its top.
    let mut end = row().gap(px(look, "--iro-space-1")).pr(px(look, "--iro-space-2"));
    if switches(s) {
        let open = s.view == View::Settings;
        let settings = IconButton::new(icon_of(View::Settings), "Settings").key("open-settings").active(open);
        // A second click goes back.
        let to = if open { View::Capture } else { View::Settings };
        end = end.child(settings.on_press(move |s: &mut App| app::show(s, to)).build(look));
    }
    if s.own_frame {
        end = end
            .child(window_button(look, &MINIMIZE, "Minimize", curtain::minimize))
            .child(if maximized {
                window_button(look, &RESTORE, "Restore down", |_, tx| tx.toggle_maximized())
            } else {
                window_button(look, &MAXIMIZE, "Maximize", |_, tx| tx.toggle_maximized())
            })
            .child(window_button(look, &icons::CLOSE, "Close", curtain::close));
    }

    let bar = row()
        .w_full()
        .h(HEIGHT)
        .items_center()
        .gap(px(look, "--iro-space-4"))
        .child(side(row().pl(px(look, "--iro-space-4")).child(brand(look))).key("header-start"))
        .children(switches(s).then(|| pages(s, look, layer)))
        .child(side(end).justify_end().key("header-end"));
    // Windows' own title bar has Windows' menu.
    if s.own_frame { with_menu(s, look, maximized, bar.window_drag(), layer) } else { bar }
}
