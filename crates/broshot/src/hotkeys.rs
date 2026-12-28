//! Hotkeys: the row of each capture in Settings: its hotkeys are buttons, and a press on one waits for the new keys. It says
//! which don't work, also over the Capture page, and offers free ones.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use broshot_core::settings::{Hotkeys, MOST_HOTKEYS, Settings};
use iro_ui::rune::{El, Tx, row};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, Computed, IconButton, Kbd, Size, Variant, Within, icons, tooltip};

use crate::app::{self, App, View};
use crate::capture::{Config, Heard, Kind, Standing, caps};
use crate::parts::kinds::icon_of;
use crate::parts::rows::{card_with, setting};
use crate::shell::Notice;
use crate::theme::{px, words};
use crate::{config, format};

// ── Constants ─────────────────────────────
/// A hotkey's least width, so its button stays as it is while it waits for new keys.
const LEAST: f32 = 132.0;
const HINT: &str = "Click a hotkey, then press the new keys. Esc cancels, Backspace clears it.";

// ── Private helpers ───────────────────────
fn standing(s: &App, kind: Kind) -> &[Standing] {
    let place = Kind::ALL.iter().position(|one| *one == kind);
    s.standing.as_ref().zip(place).map_or(&[], |(all, place)| &all[place])
}

/// Gives a capture `keys` in place of its hotkey at `at`, or as one more. They leave the capture that had them.
fn set(s: &mut App, kind: Kind, at: usize, keys: String) {
    let own = kind.of_mut(&mut s.settings.hotkeys);
    let at = at.min(own.len());
    match own.get_mut(at) {
        Some(before) => *before = keys.clone(),
        None => own.push(keys.clone()),
    }
    for other in Kind::ALL {
        let mut place = 0..;
        other
            .of_mut(&mut s.settings.hotkeys)
            .retain(|one| place.next().is_some_and(|place| *one != keys || (other, place) == (kind, at)));
    }
}

/// What's wrong with a capture's hotkeys, in words.
fn trouble(s: &App, kind: Kind) -> Option<String> {
    let wrong = |(at, standing): (usize, &Standing)| {
        let keys = caps(kind.of(&s.settings.hotkeys).get(at)?).join(" + ");
        match standing {
            Standing::Taken { by: Some(by), .. } => Some(format!("{by} most likely has {keys}.")),
            Standing::Taken { by: None, .. } => Some(format!("Another app has {keys}.")),
            Standing::Wrong => Some(format!("Windows doesn't take {keys}.")),
            Standing::Works => None,
        }
    };
    standing(s, kind).iter().enumerate().find_map(wrong)
}

/// Free keys for each hotkey of a capture that's taken, and its place.
fn offered(s: &App, kind: Kind) -> impl Iterator<Item = (usize, &str)> {
    standing(s, kind).iter().enumerate().filter_map(|(at, standing)| match standing {
        Standing::Taken { free, .. } => Some((at, free.as_deref()?)),
        _ => None,
    })
}

/// Makes a change of the hotkeys show at once: the row would slide past its card and back otherwise.
fn at_once(change: impl Fn(&mut App) + 'static) -> impl Fn(&mut App, &mut Tx) {
    move |s, tx| {
        tx.instant();
        change(s);
    }
}

/// Waits for new keys, or stops when it waited for these already.
fn listen(s: &mut App, kind: Kind, at: usize) {
    if s.listening == Some((kind, at)) {
        return stop_listening(s);
    }
    s.listening = Some((kind, at));
    s.captures.listen(true);
}

/// A hotkey as a button; at the place after the last, the one that adds it.
fn hotkey(s: &App, c: &Rc<Computed>, kind: Kind, at: usize) -> El {
    let keys = kind.of(&s.settings.hotkeys).get(at).map(|keys| caps(keys).join(" + "));
    let waits = s.listening == Some((kind, at));
    let label = if waits { "Press the keys".into() } else { keys.unwrap_or_else(|| "Not set".into()) };
    let button = Button::new(label).key(format!("hotkey-{}-{at}", kind.word())).size(Size::Sm).pressed(waits);
    button.on_press(at_once(move |s| listen(s, kind, at))).build(c).min_w(LEAST).justify_center()
}

// ── Public API ────────────────────────────
/// What the capture thread goes by. A test with a picture for a screen leaves the hotkeys alone.
pub fn config(settings: &Settings) -> Config {
    let hotkeys = config::screen().is_none().then(|| settings.hotkeys.clone());
    Config { capture: settings.capture.clone(), hotkeys, theme: settings.look.theme }
}

/// The keys of a capture's first hotkey, short; none when it has no hotkey.
pub fn keycaps(s: &App, within: &impl Within, kind: Kind) -> Option<El> {
    let keys = kind.of(&s.settings.hotkeys).first()?;
    let short = |key: String| if key == "Print Screen" { "PrtSc".into() } else { key };
    let caps = caps(keys).into_iter().map(|key| Kbd::new(short(key)).build(within));
    Some(row().gap(px(within, "--iro-space-1")).items_center().children(caps))
}

/// Something was pressed for the hotkey that waits.
pub fn heard(s: &mut App, heard: Heard) {
    let Some((kind, at)) = s.listening else { return };
    match heard {
        Heard::Keys(keys) => set(s, kind, at, keys),
        Heard::Clear => {
            let own = kind.of_mut(&mut s.settings.hotkeys);
            if at < own.len() {
                own.remove(at);
            }
        }
        Heard::Cancel => {}
    }
    stop_listening(s);
}

pub fn stop_listening(s: &mut App) {
    if s.listening.take().is_some() {
        s.captures.listen(false);
    }
}

fn line(s: &App, look: &Look, kind: Kind) -> El {
    let word = kind.word();
    let count = kind.of(&s.settings.hotkeys).len();
    let adding = s.listening == Some((kind, count));
    let control = |c: &Rc<Computed>| {
        let offer = offered(s, kind).next().map(|(at, keys)| {
            let label = format!("Use {}", caps(keys).join(" + "));
            let keys = keys.to_string();
            let button = Button::new(label).key(format!("offer-{word}")).size(Size::Sm).variant(Variant::Primary);
            button.on_press(at_once(move |s| set(s, kind, at, keys.clone()))).build(c)
        });
        // One that's being added shows its place already; a capture without any has the place for its first.
        let shown = if adding || count == 0 { count + 1 } else { count };
        let more = IconButton::new(&icons::PLUS, "Add another hotkey").key(format!("more-{word}"));
        let more = more.disabled(count == 0 || count >= MOST_HOTKEYS);
        let more = more.on_press(at_once(move |s| listen(s, kind, kind.of(&s.settings.hotkeys).len())));
        let clear = Button::new("Clear").key(format!("clear-{word}")).size(Size::Sm).variant(Variant::Ghost);
        let clear = clear.disabled(count == 0).on_press(at_once(move |s| {
            stop_listening(s);
            kind.of_mut(&mut s.settings.hotkeys).clear();
        }));
        let line = row().flex_wrap().gap(px(c, "--iro-space-1")).items_center().justify_end();
        let line = line.children(offer).children((0..shown).map(|at| hotkey(s, c, kind, at)));
        line.child(more.build(c)).child(clear.build(c))
    };
    let item = setting(kind == Kind::Area, kind.name(), control).icon(icon_of(kind));
    let trouble = trouble(s, kind);
    item.description_more(move |_| {
        trouble.map_or_else(row, |trouble| words(look, trouble, "--iro-text-xs", "--iro-danger").wrap())
    })
    .build(look)
}

/// The hotkeys in Settings.
pub fn card(s: &App, look: &Look) -> El {
    let reset = Button::new("Reset").key("reset-hotkeys").size(Size::Sm).variant(Variant::Ghost);
    let reset = reset.disabled(s.settings.hotkeys == Hotkeys::default()).on_press(at_once(|s| {
        stop_listening(s);
        s.settings.hotkeys = Hotkeys::default();
    }));
    let reset = tooltip(reset.build(look), "Back to Print Screen, alone and with Alt, Ctrl and Shift");
    let mut rows: Vec<El> = Kind::ALL.map(|kind| line(s, look, kind)).into();
    let hint = words(look, HINT, "--iro-text-xs", "--iro-fg-3").wrap();
    let [small, space] = ["--iro-space-2", "--iro-space-3"].map(|space| px(look, space));
    rows.push(row().w_full().px(space).pt(small).pb(space).child(hint));
    card_with(look, &icons::KEYBOARD, "Hotkeys", Some(reset), rows)
}

/// Says over the captures that hotkeys don't work, with what helps; nothing while they all do.
pub fn notice(s: &App, look: &Look) -> Option<El> {
    let troubled: Vec<(Kind, String)> =
        Kind::ALL.into_iter().filter_map(|kind| Some((kind, trouble(s, kind)?))).collect();
    let (_, why) = troubled.first()?;
    let names = format::list(&troubled.iter().map(|(kind, _)| kind.name()).collect::<Vec<_>>());
    let line = match troubled.len() {
        1 => format!("A hotkey for {names} doesn't work. {why}"),
        _ => format!("Hotkeys for {names} don't work. {why}"),
    };
    let all = Button::new("Use free keys").key("offer-all").size(Size::Sm).on_press(|s: &mut App| {
        let free = |kind| offered(s, kind).map(|(at, keys)| (kind, at, keys.to_string())).collect::<Vec<_>>();
        let free: Vec<_> = Kind::ALL.into_iter().flat_map(free).collect();
        free.into_iter().for_each(|(kind, at, keys)| set(s, kind, at, keys));
    });
    let change = Button::new("Hotkeys").key("to-hotkeys").size(Size::Sm).variant(Variant::Ghost);
    let change = change.on_press(|s: &mut App, _: &mut Tx| app::show(s, View::Settings));
    let free = troubled.iter().any(|(kind, _)| offered(s, *kind).next().is_some());
    let actions = free.then_some(all).into_iter().chain([change]);
    Some(Notice::new(BannerTone::Warning, line).actions(actions).build(look))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    fn keys(keys: &str) -> Heard {
        Heard::Keys(keys.into())
    }

    #[test]
    fn a_taken_hotkey_is_replaced_by_the_free_one_it_offers() {
        let mut rt = fake::window(fake::with_taken_hotkey());
        rt.click_by_role("button", "Use free keys");
        assert_eq!(rt.state.settings.hotkeys.area, ["ctrl+shift+1"]);
    }

    #[test]
    fn a_click_on_a_hotkey_waits_for_its_new_keys() {
        let mut rt = fake::window(App { view: View::Settings, ..fake::app() });
        let press = |rt: &mut iro_ui::rune::Runtime<App>, key: &str| {
            rt.click(key);
            rt.frame(0.5);
        };
        let hear = |rt: &mut iro_ui::rune::Runtime<App>, what: Heard| {
            rt.update(|s, _| heard(s, what));
            rt.frame(0.5);
        };
        press(&mut rt, "hotkey-area-0");
        assert_eq!(rt.state.listening, Some((Kind::Area, 0)));
        hear(&mut rt, keys("ctrl+r"));
        assert_eq!(rt.state.settings.hotkeys.area, ["ctrl+r"]);
        // And one more beside it.
        let clear = |rt: &iro_ui::rune::Runtime<App>| rt.presented("clear-area").expect("it's drawn").0[0];
        let before = clear(&rt);
        rt.click("more-area");
        for _ in 0..10 {
            rt.frame(1.0 / 60.0);
            assert_eq!(clear(&rt), before, "nothing slides out of the row");
        }
        hear(&mut rt, keys("printscreen"));
        assert_eq!(rt.state.settings.hotkeys.area, ["ctrl+r", "printscreen"]);
        // Backspace takes only the one that waits; Escape and a second click leave it.
        press(&mut rt, "hotkey-area-0");
        hear(&mut rt, Heard::Clear);
        press(&mut rt, "hotkey-area-0");
        hear(&mut rt, Heard::Cancel);
        press(&mut rt, "hotkey-area-0");
        press(&mut rt, "hotkey-area-0");
        assert_eq!(rt.state.listening, None);
        assert_eq!(rt.state.settings.hotkeys.area, ["printscreen"]);
        press(&mut rt, "clear-area");
        assert!(rt.state.settings.hotkeys.area.is_empty());
        press(&mut rt, "reset-hotkeys");
        assert_eq!(rt.state.settings.hotkeys, Hotkeys::default());
    }

    #[test]
    fn keys_belong_to_one_capture() {
        let mut s = fake::app();
        s.listening = Some((Kind::Window, 1));
        heard(&mut s, keys("printscreen"));
        let hotkeys = &s.settings.hotkeys;
        assert_eq!((hotkeys.window.len(), hotkeys.area.len(), s.listening), (2, 0, None));
        // The same keys twice for one capture are one hotkey.
        s.listening = Some((Kind::Window, 0));
        heard(&mut s, keys("printscreen"));
        assert_eq!(s.settings.hotkeys.window, ["printscreen"]);
    }
}
