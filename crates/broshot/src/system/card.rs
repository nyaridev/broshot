//! Card: says in the corner of the screen what came of a screenshot, with the picture and what can be done with it. It takes
//! no focus and is gone after a moment, unless the pointer is on it. The next screenshot doesn't show it.

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::sync::Arc;

use broshot_core::Picture;
use broshot_core::settings::Theme;
use iro_ui::rune::{
    self, Align, AppHandle, Cx, DisplayTarget, El, KeyPolicy, OverlayHandle, OverlayInput, OverlayOptions,
    OverlayPlacement, OverlaySpec, Pixels, ScreenEdge, SurfaceFit, Tx, col, el, row,
};
use iro_ui::{IconButton, Panel, icons};

use crate::app::{self, App};
use crate::theme::{self, color, px, title, words};
use crate::wake::Wake;
use crate::{editor, folders, library, viewer};

// ── Constants ─────────────────────────────
/// The card with the clear room around it for its shadow, and how far that is from the screen's corner.
const SIZE: (f32, f32) = (448.0, 176.0);
const ROOM: f32 = 24.0;
/// The picture's place.
const PICTURE: (f32, f32) = (112.0, 72.0);
/// How long it stays, in seconds; one with a warning longer.
const STAYS: f64 = 5.0;
const WARNS: f64 = 12.0;

#[cfg(debug_assertions)]
const SCENES: &[Scene] = &[
    ("light", |c| pretend(c, Theme::Light, false)),
    ("dark", |c| pretend(c, Theme::Dark, false)),
    ("warning", |c| pretend(c, Theme::Dark, true)),
];
#[cfg(not(debug_assertions))]
const SCENES: &[Scene] = &[];

// ── Types ─────────────────────────────────
/// A named state of the card, for a picture.
type Scene = (&'static str, fn(&mut Card));

/// What the card says.
pub struct Says {
    title: String,
    detail: String,
    warning: bool,
    picture: Option<Arc<Picture>>,
    path: Option<PathBuf>,
}

#[derive(Default)]
pub struct Card {
    /// The app and the card's own window; none on made-up data.
    live: Option<(AppHandle<App>, OverlayHandle<Card>)>,
    theme: Theme,
    says: Option<Says>,
    pixels: Pixels,
    /// When it goes, on its own clock; none while the pointer is on it.
    until: Option<f64>,
}

impl Says {
    pub fn new(title: impl Into<String>, detail: String) -> Says {
        Says { title: title.into(), detail, warning: false, picture: None, path: None }
    }

    /// Something went wrong.
    pub fn warning(title: impl Into<String>, why: String) -> Says {
        Says { warning: true, ..Says::new(title, why) }
    }

    /// With the screenshot it's about, and its file when it has one.
    pub fn of(self, picture: &Arc<Picture>, path: Option<PathBuf>) -> Says {
        Says { picture: Some(picture.clone()), path, ..self }
    }
}

// ── Private helpers ───────────────────────
#[cfg(any(test, debug_assertions))]
fn pretend(c: &mut Card, theme: Theme, warning: bool) {
    let picture = Arc::new(crate::fake::screenshot(3));
    let path = Some(PathBuf::from("C:/path/to/Screenshots/2026/06/Firefox_2026-06-15_14-05-09.png"));
    let says = if warning {
        Says::warning("Saved in the safe folder", "The folder D:\\Screenshots isn't there.".into())
    } else {
        Says::new("Saved and copied", "Firefox_2026-06-15_14-05-09.png in 06".into())
    };
    c.theme = theme;
    fill(c, says.of(&picture, path));
}

fn fill(c: &mut Card, says: Says) {
    let shown = c.says.as_ref().and_then(|says| says.picture.as_ref());
    if let Some(picture) = says.picture.as_ref().filter(|new| shown.is_none_or(|shown| !Arc::ptr_eq(shown, new))) {
        // Twice as many as points, for a sharp screen.
        let small = picture.fitted(PICTURE.0 as u32 * 2, PICTURE.1 as u32 * 2);
        c.pixels.set(small.width, small.height, small.rgba);
    }
    c.says = Some(says);
}

fn hide(c: &mut Card) {
    c.until = None;
    if let Some((_, own)) = &c.live {
        own.fade_out(std::time::Duration::from_millis(160));
    }
}

/// Does something with the card's screenshot in the app, and closes.
fn with_app(c: &mut Card, act: fn(&mut App, PathBuf, &mut Tx)) {
    let path = c.says.as_ref().and_then(|says| says.path.clone());
    if let (Some((app, _)), Some(path)) = (&c.live, path) {
        app.update(move |s, tx| act(s, path, tx));
    }
    hide(c);
}

fn view(c: &Card, cx: &mut Cx<Card>) -> El {
    let look = theme::look(c.theme, cx);
    let Some(says) = &c.says else { return el() };
    let gap = px(&*look, "--iro-space-3");
    let small = px(&*look, "--iro-space-1");
    let button = |icon, label: &str, act: fn(&mut Card)| {
        IconButton::new(icon, label).key(format!("card-{}", label.to_lowercase())).on_press(act).build(&*look)
    };
    let picture = says.picture.is_some().then(|| {
        let shown = el().w(PICTURE.0).h(PICTURE.1).radius(px(&*look, "--iro-radius-md"));
        let shown = shown.fill(color(&*look, "--iro-surface-2")).pixels_fit(&c.pixels, SurfaceFit::Fit);
        shown.border(1.0, color(&*look, "--iro-line")).role("img").label("Screenshot")
    });
    let name = title(&*look, says.title.as_str()).truncate();
    let tone = if says.warning { "--iro-danger" } else { "--iro-fg-2" };
    let detail = (!says.detail.is_empty()).then(|| {
        let detail = words(&*look, says.detail.as_str(), "--iro-text-sm", tone);
        if says.warning { detail.wrap_anywhere().max_lines(2) } else { detail.truncate() }
    });
    let file = says.path.is_some();
    let actions = row().gap(small).children(file.then(|| {
        row().gap(small).children([
            button(&icons::PENCIL, "Edit", |c| with_app(c, edit)),
            button(&icons::IMAGES, "Show in the library", |c| with_app(c, show_in_library)),
            button(&icons::FOLDER_OPEN, "Show in its folder", |c| with_app(c, folders::reveal)),
        ])
    }));
    let text = col().grow(1.0).min_w(0.0).min_h(PICTURE.1).gap(small).child(name).children(detail);
    let text = text.child(el().grow(1.0)).child(actions);
    let close = button(&icons::CLOSE, "Close", hide);
    let inside = row().w_full().gap(gap).items_start().children(picture).child(text).child(close);
    let card = Panel::new().build(&*look, |_| inside).w_full().hit().role("status");
    let card = card.on_hover_change(
        |c: &mut Card, over: bool, tx: &mut Tx| {
            if over { c.until = None } else { stay(c, STAYS / 2.0, tx) }
        },
    );
    // One with little to say is lower, and stays in the corner.
    col().size(SIZE.0, SIZE.1).padding(ROOM).justify_end().child(card)
}

fn stay(c: &mut Card, seconds: f64, tx: &mut Tx) {
    c.until = Some(tx.clock() + seconds);
    Wake::Card.after(tx, seconds);
}

fn poll(c: &mut Card, now: f64, tx: &mut Tx) -> bool {
    let Some(until) = c.until else { return false };
    if now >= until {
        hide(c);
    } else {
        Wake::Card.after(tx, until - now);
    }
    false
}

fn edit(s: &mut App, path: PathBuf, _: &mut Tx) {
    editor::open_file(s, path);
    app::open(s);
}

fn show_in_library(s: &mut App, path: PathBuf, _: &mut Tx) {
    app::open(s);
    library::changed(s);
    viewer::open_file(s, path);
}

// ── Public API ────────────────────────────
/// Makes the card, hidden until `show`.
pub fn add(window: &mut rune::App<App>) -> OverlayHandle<Card> {
    let app = window.handle();
    let options = OverlayOptions {
        placement: Some(OverlayPlacement::Edge {
            edge: ScreenEdge::Bottom,
            margin: 0.0,
            align: Align::End,
            inset: 0.0,
        }),
        display: DisplayTarget::UnderPointer,
        keys: KeyPolicy::None,
        input: OverlayInput::Regions,
        exclude_from_capture: true,
        ..OverlayOptions::default()
    };
    // Its graphics memory goes with it: most of the time it isn't there.
    let spec = OverlaySpec::new("card", SIZE, view).options(options).poll(poll).scenes(SCENES);
    let card = window.overlay(spec.release_gpu_when_hidden(), Card::default());
    let own = card.clone();
    card.update(move |c, _| c.live = Some((app, own)));
    card
}

/// Shows what came of a screenshot.
pub fn show(s: &App, says: Says) {
    let Some(card) = &s.shots.card else { return };
    let theme = s.settings.look.theme;
    card.set_display(DisplayTarget::UnderPointer);
    card.update(move |c, tx| {
        c.theme = theme;
        stay(c, if says.warning { WARNS } else { STAYS }, tx);
        fill(c, says);
    });
    card.show();
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::{Env, Runtime};

    use super::*;

    #[test]
    fn a_card_offers_what_its_file_can() {
        let mut card = Card::default();
        pretend(&mut card, Theme::Dark, false);
        let mut rt = Runtime::new(card, view, SIZE, Env::new(false, 1.0));
        rt.frame(0.0);
        for label in ["Edit", "Show in the library", "Show in its folder", "Close"] {
            rt.click_by_role("button", label);
        }
        rt.update(|c, _| fill(c, Says::new("Copied", String::new())));
        rt.frame(0.1);
        assert!(rt.elements().iter().all(|e| e.exiting || !e.path.contains("card-edit")), "there's no file to edit");
    }
}
