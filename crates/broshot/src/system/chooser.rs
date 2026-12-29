//! Chooser: asks at the pointer which preset saves the screenshot that was just taken. Closing it any other way saves with
//! the usual one: only "Don't save" lets a screenshot go.

// ── Imports ───────────────────────────────
use broshot_core::settings::Theme;
use iro_ui::icons;
use iro_ui::rune::{self, AppHandle, Cx, DisplayTarget, El, Key, KeyEvent, OverlayHandle, Tx};

use super::popup::{self, Row};
use crate::app::App;
use crate::{shots, theme};

// ── Constants ─────────────────────────────
const LIST: &str = "choose-preset";
/// The window's width, and the height of the menu without its presets and of one, for the size it opens with.
const WIDTH: f32 = 300.0;
const AROUND: f32 = 110.0;
const EACH: f32 = 34.0;

#[cfg(debug_assertions)]
const SCENES: &[Scene] = &[("light", |c| pretend(c, Theme::Light)), ("dark", |c| pretend(c, Theme::Dark))];
#[cfg(not(debug_assertions))]
const SCENES: &[Scene] = &[];

// ── Types ─────────────────────────────────
/// A named state of the menu, for a picture.
type Scene = (&'static str, fn(&mut Chooser));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Preset(u32),
    Usual,
    Drop,
}

#[derive(Default)]
pub struct Chooser {
    /// The app and the menu's own window; none on made-up data.
    live: Option<(AppHandle<App>, OverlayHandle<Chooser>)>,
    theme: Theme,
    presets: Vec<(u32, String)>,
    /// It was answered, so what closes it says nothing more.
    done: bool,
}

// ── Private helpers ───────────────────────
#[cfg(any(test, debug_assertions))]
fn pretend(c: &mut Chooser, theme: Theme) {
    c.theme = theme;
    c.presets = vec![(1, "Screenshots".into()), (2, "Invoices".into()), (3, "Bug reports".into())];
}

fn answer(c: &mut Chooser, picked: Picked) {
    if std::mem::replace(&mut c.done, true) {
        return;
    }
    if let Some((app, own)) = &c.live {
        app.update(move |s, _| shots::chosen(s, picked));
        own.hide();
    }
}

fn choose(c: &mut Chooser, index: usize) {
    let picked = c.presets.get(index).map_or(Picked::Drop, |(id, _)| Picked::Preset(*id));
    answer(c, picked);
}

fn view(c: &Chooser, cx: &mut Cx<Chooser>) -> El {
    let look = theme::look(c.theme, cx);
    let presets = c.presets.iter().map(|(_, name)| Row::Act(&icons::FOLDER, name.clone()));
    let rows = presets.chain([Row::Line, Row::Act(&icons::BAN, "Don't save".into())]).collect();
    popup::menu(&look, LIST, "Save to", rows, choose)
}

fn key(c: &mut Chooser, event: &KeyEvent, _: &mut Tx) -> bool {
    let close = event.key == Key::Escape;
    if close {
        answer(c, Picked::Usual);
    }
    close
}

/// A click anywhere else takes the focus.
fn focused(c: &mut Chooser, front: bool, _: &mut Tx) {
    if !front {
        answer(c, Picked::Usual);
    }
}

// ── Public API ────────────────────────────
/// Makes the chooser, hidden until `show`.
pub fn add(window: &mut rune::App<App>) -> OverlayHandle<Chooser> {
    let app = window.handle();
    let spec = popup::window(LIST, (WIDTH, 300.0), view, false).on_key(key).on_focus(focused).scenes(SCENES);
    let chooser = window.overlay(spec, Chooser::default());
    let own = chooser.clone();
    chooser.update(move |c, _| c.live = Some((app, own)));
    chooser
}

/// Asks for the screenshots that wait.
pub fn show(s: &mut App) {
    let Some(chooser) = s.shots.chooser.clone() else { return shots::chosen(s, Picked::Usual) };
    let presets: Vec<(u32, String)> =
        s.settings.presets.iter().map(|preset| (preset.id, preset.name.clone())).collect();
    let theme = s.settings.look.theme;
    chooser.resize((WIDTH, AROUND + EACH * presets.len() as f32));
    chooser.update(move |c, tx| {
        (c.theme, c.presets, c.done) = (theme, presets, false);
        tx.focus(LIST, false);
    });
    chooser.set_display(DisplayTarget::UnderPointer);
    chooser.show();
    chooser.request_keys();
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::{Env, Runtime};

    use super::*;

    #[test]
    fn a_preset_or_nothing_is_picked_once() {
        let mut chooser = Chooser::default();
        pretend(&mut chooser, Theme::Dark);
        let mut rt = Runtime::new(chooser, view, (WIDTH, 400.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt.click_by_role("menuitem", "Invoices");
        assert!(rt.state.done);
        rt.click_by_role("menuitem", "Don't save");
    }
}
