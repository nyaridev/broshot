//! Hotkeys: the row of each capture in Settings: its hotkeys are buttons with their keys, and a press on one waits for new
//! ones. It says which don't work, also over the Capture page, and offers free ones.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use broshot_core::settings::{Hotkeys, MOST_HOTKEYS, Settings};
use iro_ui::rune::{El, Tx, col, row};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, Computed, Kbd, ListItem, Size, Variant, icons, tooltip};

use crate::app::App;
use crate::capture::{Config, Heard, Kind, Standing, caps};
use crate::parts::press::{self, Face};
use crate::parts::{kinds, rows};
use crate::settings_page::{self, Section};
use crate::shell::Notice;
use crate::theme::{hint, px, toned, words};
use crate::{config, format, motion};

// ── Constants ─────────────────────────────
/// A hotkey's least width, so its button stays as it is while it waits for new keys.
const LEAST: f32 = 144.0;
/// Where a row's name starts, after its icon, and the room for the icon, the name and what's under it.
const NAMES: f32 = 32.0;
const WORDS: f32 = 240.0;

// ── Private helpers ───────────────────────
fn standing(s: &App, kind: Kind) -> &[Standing] {
    let place = Kind::ALL.iter().position(|one| *one == kind);
    s.standing.as_ref().zip(place).map_or(&[], |(all, place)| &all[place])
}

fn standings(s: &mut App, kind: Kind) -> Option<&mut Vec<Standing>> {
    let place = Kind::ALL.iter().position(|one| *one == kind)?;
    s.standing.as_mut().map(|all| &mut all[place])
}

/// Gives a capture `keys` in place of its hotkey at `at`, or as one more. They leave the capture that had them.
fn set(s: &mut App, kind: Kind, at: usize, keys: String) {
    let own = kind.of_mut(&mut s.settings.hotkeys);
    let at = at.min(own.len());
    match own.get_mut(at) {
        Some(before) => *before = keys.clone(),
        None => own.push(keys.clone()),
    }
    // What's known of the keys before isn't true of these; Windows says how it went in a moment.
    if let Some(one) = standings(s, kind).and_then(|all| all.get_mut(at)) {
        *one = Standing::Works;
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

/// Waits for new keys, or stops when it waited for these already.
fn listen(s: &mut App, kind: Kind, at: usize) {
    if s.listening == Some((kind, at)) {
        return stop_listening(s);
    }
    s.listening = Some((kind, at));
    s.captures.listen(true);
}

fn key(kind: Kind, at: usize) -> String {
    format!("hotkey-{}-{at}", kind.word())
}

/// A hotkey as the keys it's made of, which waits for new ones once it's pressed; at the place after the last, the button
/// that adds it.
fn hotkey(s: &App, look: &Look, kind: Kind, at: usize) -> El {
    let keys = kind.of(&s.settings.hotkeys).get(at).map(|keys| caps(keys));
    let waits = s.listening == Some((kind, at));
    let name = keys.as_ref().map_or("Not set".into(), |keys| keys.join(" + "));
    let inside = match keys {
        _ if waits => words(look, "Press the keys", "--iro-text-sm", "--iro-fg"),
        Some(keys) => {
            let caps = keys.into_iter().map(|key| Kbd::new(key).build(look));
            row().gap(px(look, "--iro-space-1")).items_center().children(caps)
        }
        None => words(look, "Add keys", "--iro-text-sm", "--iro-fg-2"),
    };
    let inside =
        motion::swap(look, if waits { "waits".into() } else { format!("keys-{name}") }, inside).animated_changes();
    let height = px(look, "--iro-control-md");
    let shape = row().h(height).min_w(LEAST).px(px(look, "--iro-space-3")).items_center().justify_center();
    let edge = Some(if waits { "--iro-focus" } else { "--iro-line-strong" });
    let face = Face { radius: height / 2.0, fill: "var(--iro-field)", over: "var(--iro-field-hover)", edge };
    let label = format!("{}: {name}. Change it", kind.name());
    press::button(look, key(kind, at), label, face, shape.child(inside), move |s, _| listen(s, kind, at))
}

/// A line under a capture's row, which starts where its name does.
fn under(look: &Look, words: El, buttons: impl IntoIterator<Item = El>) -> El {
    let (small, space) = (px(look, "--iro-space-2"), px(look, "--iro-space-3"));
    let line = row().w_full().flex_wrap().gap(small).items_center().px(space).pl(space + NAMES).pb(space);
    line.child(words.wrap().grow(1.0)).children(buttons)
}

/// What can be done to the hotkey that waits; nothing while none of this capture does.
fn waiting(s: &App, look: &Look, kind: Kind) -> Option<El> {
    let (_, at) = s.listening.filter(|(one, _)| *one == kind)?;
    let count = kind.of(&s.settings.hotkeys).len();
    let button = |label: &str, key: &str| Button::new(label).key(format!("{key}-{}", kind.word())).size(Size::Sm);
    // The button goes with its press, so the keyboard goes on with the hotkey.
    let clear = (at < count).then(|| {
        let clear = button("Clear", "clear").on_press(move |s: &mut App, tx: &mut Tx| {
            heard(s, Heard::Clear);
            tx.focus(key(kind, 0), false);
        });
        clear.build(look)
    });
    let more = (at < count && count < MOST_HOTKEYS).then(|| {
        let more = button("Add another", "more").icon(&icons::PLUS).on_press(move |s: &mut App, tx: &mut Tx| {
            listen(s, kind, count);
            tx.focus(key(kind, count), false);
        });
        more.build(look)
    });
    let say = hint(look, "Press the new keys, or Esc to leave them as they are.");
    Some(under(look, say, clear.into_iter().chain(more)))
}

/// What's wrong with a capture's hotkeys, with a free one to take instead.
fn troubled(s: &App, look: &Look, kind: Kind) -> Option<El> {
    let why = words(look, trouble(s, kind)?, "--iro-text-sm", "--iro-danger");
    let offer = offered(s, kind).next().map(|(at, keys)| {
        let button = Button::new(format!("Use {}", caps(keys).join(" + "))).size(Size::Sm);
        let keys = keys.to_string();
        let button = button.key(format!("offer-{}", kind.word()));
        button.on_press(move |s: &mut App| set(s, kind, at, keys.clone())).build(look)
    });
    Some(under(look, why, offer))
}

fn line(s: &App, look: &Look, kind: Kind) -> El {
    let word = kind.word();
    let count = kind.of(&s.settings.hotkeys).len();
    // One that's being added shows its place already; a capture without any has the place for its first.
    let adding = s.listening == Some((kind, count));
    let shown = if adding || count == 0 { count + 1 } else { count };
    let control = |_: &Rc<Computed>| {
        let small = px(look, "--iro-space-2");
        // Each is at once where it belongs and as wide as its keys. Only what's in it fades: gliding there, its background
        // comes apart from the keys.
        let keys = (0..shown).map(|at| motion::swap(look, key(kind, at), hotkey(s, look, kind, at)));
        let keys = row().w_full().flex_wrap().gap(small).py(small).justify_end().children(keys);
        keys.instant_changes()
    };
    let item = ListItem::new(kind.name()).description(kinds::about(kind, s.settings.capture.all_screens));
    let item = item.start(move |_| kinds::glyph(&toned(look, "--iro-fg-2"), kind, 18.0)).actions(control);
    let item = if kind == Kind::Area { item } else { item.follows(false) };
    let mut item = item.build(look);
    // The hotkeys have all the room beside the words, however many there are: room that grew with them would carry a new one
    // in from outside the card.
    if let (Some(keys), Some(words)) = (item.children.pop(), item.children.pop()) {
        item = item.child(words.grow(0.0).flex_basis(WORDS)).child(keys.grow(1.0).flex_basis(0.0));
    }
    let line = col().w_full().child(item);
    let line = line.child(motion::fold(look, format!("trouble-{word}"), troubled(s, look, kind)));
    line.child(motion::fold(look, format!("waiting-{word}"), waiting(s, look, kind))).key(format!("keys-{word}"))
}

// ── Public API ────────────────────────────
/// What the capture thread goes by. A test with a picture for a screen leaves the hotkeys alone.
pub fn config(settings: &Settings) -> Config {
    let hotkeys = config::screen().is_none().then(|| settings.hotkeys.clone());
    Config { capture: settings.capture.clone(), hotkeys, theme: settings.look.theme }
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
                if let Some(all) = standings(s, kind).filter(|all| at < all.len()) {
                    all.remove(at);
                }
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

/// The hotkeys in Settings.
pub fn card(s: &App, look: &Look) -> El {
    let reset = Button::new("Reset all").key("reset-hotkeys").size(Size::Sm).variant(Variant::Ghost);
    let reset = reset.disabled(s.settings.hotkeys == Hotkeys::default()).on_press(|s: &mut App| {
        stop_listening(s);
        s.settings.hotkeys = Hotkeys::default();
    });
    let reset = tooltip(reset.build(look), "Back to Print Screen, alone and with Alt, Ctrl and Shift");
    let about = "They work in every app. Click one to change it, clear it or add another.";
    let lines = Kind::ALL.map(|kind| line(s, look, kind)).into();
    // Its words end where the hotkeys do.
    rows::card(look, "Hotkeys", Some(about), Some(reset.mr(-px(look, "--iro-space-2"))), lines)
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
    let change = change.on_press(|s: &mut App| settings_page::show(s, Section::Screenshots));
    let free = troubled.iter().any(|(kind, _)| offered(s, *kind).next().is_some());
    let actions = free.then_some(all).into_iter().chain([change]);
    Some(Notice::new(BannerTone::Warning, line).actions(actions).build(look))
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::{Key, KeyEvent, Runtime};

    use super::*;
    use crate::app::View;
    use crate::fake;

    fn keys(keys: &str) -> Heard {
        Heard::Keys(keys.into())
    }

    #[test]
    fn a_taken_hotkey_is_replaced_by_the_free_one_it_offers() {
        let mut rt = fake::window(fake::with_taken_hotkey());
        rt.click_by_role("button", "Use free keys");
        assert_eq!(rt.state.settings.hotkeys.area, ["ctrl+shift+1"]);
        assert_eq!(trouble(&rt.state, Kind::Area), None, "nobody has those until Windows says so");
    }

    #[test]
    fn a_click_on_a_hotkey_waits_for_its_new_keys() {
        let mut rt = fake::window(App { view: View::Settings, ..fake::app() });
        let press = |rt: &mut Runtime<App>, key: &str| {
            rt.click(key);
            rt.frame(0.5);
        };
        let hear = |rt: &mut Runtime<App>, what: Heard| {
            rt.update(|s, _| heard(s, what));
            rt.frame(0.5);
        };
        press(&mut rt, "hotkey-area-0");
        assert_eq!(rt.state.listening, Some((Kind::Area, 0)));
        hear(&mut rt, keys("ctrl+r"));
        assert_eq!(rt.state.settings.hotkeys.area, ["ctrl+r"]);
        // And one more beside it; the row's right edge stays where it is.
        press(&mut rt, "hotkey-area-0");
        rt.click("more-area");
        let edge = |rt: &Runtime<App>, key: &str| rt.presented(key).map(|([x, _, width, _], _)| x + width);
        let end = edge(&rt, "hotkey-window-0").expect("it's drawn");
        let about = rt
            .elements()
            .into_iter()
            .find(|e| e.text.as_deref() == Some("Drag over a part of the screen"))
            .expect("it's drawn");
        assert!(about.rect[2] > 100.0, "the words keep their room");
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
            for at in 0..2 {
                assert!(
                    edge(&rt, &key(Kind::Area, at)).is_none_or(|edge| edge < end + 0.6),
                    "it slides out of the row"
                );
            }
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
        press(&mut rt, "hotkey-area-0");
        press(&mut rt, "clear-area");
        assert!(rt.state.settings.hotkeys.area.is_empty());
        press(&mut rt, "reset-hotkeys");
        assert_eq!(rt.state.settings.hotkeys, Hotkeys::default());
    }

    #[test]
    fn the_keyboard_adds_and_clears_a_hotkey() {
        let mut rt = fake::window(App { view: View::Settings, ..fake::app() });
        let go = |rt: &mut Runtime<App>, to: &str| {
            for _ in 0..40 {
                if fake::focused(rt).is_some_and(|key| key == to) {
                    rt.key(KeyEvent::from(Key::Enter));
                    rt.frame(0.5);
                    return;
                }
                rt.key(KeyEvent::from(Key::Tab));
                rt.frame(0.02);
            }
            panic!("Tab never came to {to}");
        };
        go(&mut rt, "hotkey-area-0");
        go(&mut rt, "more-area");
        assert_eq!(rt.state.listening, Some((Kind::Area, 1)));
        assert_eq!(fake::focused(&mut rt).as_deref(), Some("hotkey-area-1"), "it goes on there");
        rt.update(|s, _| heard(s, keys("f9")));
        rt.frame(0.5);
        go(&mut rt, "hotkey-area-0");
        go(&mut rt, "clear-area");
        assert_eq!(rt.state.settings.hotkeys.area, ["f9"]);
        assert_eq!(fake::focused(&mut rt).as_deref(), Some("hotkey-area-0"));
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
