//! Shell: the whole window. The header, under it the notices, then the page it switches to; the editor takes the place of
//! all pages. Until there's a folder for screenshots the first-run screen shows.

mod confirm;
pub mod curtain;
mod header;
pub mod leaving;
mod notice;
pub mod page;
pub mod text_menu;

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{Cx, El, ScrollSpec, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, ProgressBar, Size, Toaster, Variant};

pub use confirm::Confirm;
pub use header::HEIGHT;
pub use notice::Notice;

use crate::app::{App, View};
use crate::parts::menu;
use crate::theme::{self, color, plain, px, words};
use crate::update::{Step, install_button};
use crate::wake::Wake;
use crate::{capture_page, editor, folders, format, library, motion, presets, settings_page, shots, viewer};

// ── Private helpers ───────────────────────
/// The newer version, its download or its error, and what to do about it; nothing until one is out, or once put off.
fn update(s: &App, look: &Look) -> Option<El> {
    let state = &s.update;
    let latest = state.offered()?;
    // The line and the error after it, or the download's bar under it.
    let notice = Notice::with(BannerTone::Accent, |c| {
        let line = plain(c, state.line(latest)).wrap();
        if let Some(Step::Downloading(done)) = state.step {
            let bar = ProgressBar::new(done).label("Downloading the update").build(c);
            return col().child(line).child(bar.w(px(c, "--iro-space-6") * 6.0));
        }
        let gaps = (px(c, "--iro-space-1"), px(c, "--iro-space-3"));
        let error = state.error.as_ref();
        let error = error.map(|e| words(c, e, "--iro-text-sm", "--iro-danger").wrap().selectable(true));
        row().flex_wrap().gaps(gaps.0, gaps.1).items_center().child(line).children(error)
    });
    let mut actions = vec![install_button(s)];
    if !state.busy() {
        let later = Button::new("Later").key("later").size(Size::Sm).variant(Variant::Ghost);
        actions.push(later.on_press(|s: &mut App| s.update.put_off = s.update.latest.clone()));
    }
    Some(notice.actions(actions).build(look).key("update"))
}

/// Screenshots that are only in memory: they couldn't be saved anywhere.
fn lost(s: &App, look: &Look) -> Option<El> {
    if s.shots.lost.is_empty() {
        return None;
    }
    let line = format!("{} couldn't be saved. {}", format::count(s.shots.lost.len(), "screenshot"), s.shots.why);
    let again =
        Button::new("Try again").key("save-again").size(Size::Sm).on_press(|s: &mut App| shots::save_lost(s, None));
    let other = Button::new("Choose a folder").key("save-elsewhere").size(Size::Sm).variant(Variant::Primary);
    let other = other.on_press(|_: &mut App, tx: &mut Tx| {
        folders::pick(tx, "Choose a folder for them", |s, folder| shots::save_lost(s, Some(folder)));
    });
    Some(Notice::new(BannerTone::Danger, line).actions([again, other]).build(look).key("lost"))
}

/// The page that's open, with a key of its own.
fn page(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> (String, El) {
    if let Some(editor) = editor::view(s, look, layer) {
        return ("editor".into(), editor);
    }
    if s.view == View::Library
        && let Some(viewer) = viewer::view(s, look)
    {
        return ("viewer".into(), viewer);
    }
    let page = match s.view {
        View::Capture => capture_page::view(s, look, layer),
        View::Library => library::view(s, look, layer),
        View::Settings => settings_page::view(s, look, layer),
    };
    (format!("view-{:?}", s.view), page)
}

/// The window with the look's own round corners and a hairline along them, over the transparent one Windows gives it:
/// Windows draws no edge there (`system::edge`). Without a `radius` it's what it is.
fn corners(look: &Look, window: El, radius: f32) -> El {
    let line = el().radius(radius).border(1.0, color(look, "--iro-line-strong")).inert();
    let line = line.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).key("hairline");
    let window = window.clip_rounded(radius).key("rounded");
    let edge = (radius > 0.0).then_some(line);
    el().w_full().h_full().child(window).children(edge)
}

// ── Public API ────────────────────────────
/// What fills the window when there's no page to show, in its middle.
pub fn center(look: &Look, content: El) -> El {
    let pad = px(look, "--iro-space-6");
    let column = col().w_full().px(pad).py(pad).items_center().justify_center().grow(1.0).child(content);
    col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(column)
}

/// The window's view. Reading `cx.window_size()` runs it again at every step of a resize, which takes longer than laying
/// out what's there: so it's read only while something is open over the window, which can be as wide as that.
pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    if s.follows_size.get() {
        let (width, height) = cx.window_size();
        iro_ui::set_viewport(width, height);
        s.room.resize(width, height);
    }
    let look = theme::look(s.settings.look.theme, cx);
    let mut layer = Vec::new();
    s.room.begin();

    let mut window = col().w_full().h_full().child(header::header(s, &look, cx.is_maximized(), &mut layer));
    window = if s.ready() {
        let (key, page) = page(s, &look, &mut layer);
        window
            .child(motion::fold(&look, "lost-fold", lost(s, &look)))
            .child(motion::fold(&look, "update-fold", update(s, &look)))
            .child(motion::page(&look, key, page))
    } else {
        window.child(motion::page(&look, "first-run", folders::first_run(s, &look)))
    };

    presets::dialog(s, &theme::preset_look(s.settings.look.theme, cx), &mut layer);
    folders::question(s, &look, &mut layer);
    library::question(s, &look, &mut layer);
    leaving::dialog(s, &look, &mut layer);
    window = window.children(menu::view(s, &look, &mut layer)).children(text_menu::view(s, &look, &mut layer));
    Toaster::new("toasts", &s.toasts).on_change(|s: &mut App| &mut s.toasts, |_, _, _| {}).build(&*look, &mut layer);
    let open = !layer.is_empty();
    if open && !s.follows_size.get() {
        cx.window_size();
    }
    s.follows_size.set(open);
    let room = s.room.clone();
    let window = motion::window(&look, window).key("window").on_layout_any(move |[_, _, width, height], tx| {
        iro_ui::set_viewport(width, height);
        if !room.resize(width, height) {
            tx.live_only();
        }
        // Windows says whether it snapped the window only once that's done.
        Wake::Snapped.after(tx, 0.1);
    });
    let rounded = s.own_frame && !s.snapped && !cx.is_maximized();
    let radius = if rounded { px(&*look, "--iro-radius-2xl") } else { 0.0 };
    let window = corners(&look, iro_ui::root(&look, window, layer), radius);
    curtain::draw(s, &look, cx, radius, window)
}

#[cfg(test)]
mod press_tests;
#[cfg(test)]
mod tests;
