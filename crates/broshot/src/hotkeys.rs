//! Hotkeys: the row for each in Settings and on the Capture page: its keys, whether they work, another when they're taken,
//! and pressing new ones.

// ── Imports ───────────────────────────────
use broshot_core::settings::Settings;
use iro_ui::rune::{El, Tx, row};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, Kbd, Size, Variant, Within};

use crate::app::{self, App, View};
use crate::capture::{Config, Kind, Standing, caps};
use crate::parts::kinds::icon_of;
use crate::parts::rows::setting;
use crate::shell::Notice;
use crate::theme::{px, words};
use crate::{config, format};

// ── Private helpers ───────────────────────
fn standing(s: &App, kind: Kind) -> Option<&Standing> {
    let at = Kind::ALL.iter().position(|one| *one == kind)?;
    s.standing.as_ref().map(|all| &all[at])
}

fn set(s: &mut App, kind: Kind, keys: Option<String>) {
    // The same keys for two captures: the one that just got them keeps them.
    if keys.is_some() {
        for other in Kind::ALL {
            if other != kind && other.of(&s.settings.hotkeys) == keys.as_deref() {
                other.set(&mut s.settings.hotkeys, None);
            }
        }
    }
    kind.set(&mut s.settings.hotkeys, keys);
}

/// What's wrong with a hotkey, in words.
fn trouble(s: &App, kind: Kind) -> Option<String> {
    match standing(s, kind)? {
        Standing::Taken { by: Some(by), .. } => Some(format!("{by} most likely has these keys.")),
        Standing::Taken { by: None, .. } => Some("Another app has these keys.".into()),
        Standing::Wrong => Some("Windows doesn't take these keys.".into()),
        Standing::Off | Standing::Works => None,
    }
}

/// Free keys for a capture whose own are taken.
fn offered(s: &App, kind: Kind) -> Option<&str> {
    match standing(s, kind)? {
        Standing::Taken { free, .. } => free.as_deref(),
        _ => None,
    }
}

fn listen(s: &mut App, kind: Kind) {
    s.listening = Some(kind);
    s.captures.listen(true);
}

fn offer(kind: Kind, keys: &str) -> Button {
    let use_it = format!("Use {}", caps(keys).join(" "));
    let keys = keys.to_string();
    let button = Button::new(use_it).key(format!("offer-{}", kind.word())).size(Size::Sm);
    button.on_press(move |s: &mut App| set(s, kind, Some(keys.clone())))
}

// ── Public API ────────────────────────────
/// What the capture thread goes by. A test with a picture for a screen leaves the hotkeys alone.
pub fn config(settings: &Settings) -> Config {
    let hotkeys = config::screen().is_none().then(|| settings.hotkeys.clone());
    Config { capture: settings.capture.clone(), hotkeys, theme: settings.look.theme }
}

/// The keys for a capture, or none when it has no hotkey.
pub fn keycaps(s: &App, within: &impl Within, kind: Kind) -> Option<El> {
    let keys = kind.of(&s.settings.hotkeys)?;
    let caps = caps(keys).into_iter().map(|key| Kbd::new(key).build(within));
    Some(row().gap(px(within, "--iro-space-1")).items_center().children(caps))
}

/// New keys were pressed, or Escape.
pub fn heard(s: &mut App, keys: Option<String>) {
    let Some(kind) = s.listening else { return };
    if let Some(keys) = keys {
        set(s, kind, Some(keys));
    }
    stop_listening(s);
}

pub fn stop_listening(s: &mut App) {
    if s.listening.take().is_some() {
        s.captures.listen(false);
    }
}

/// The row of a capture's hotkey in Settings.
pub fn line(s: &App, look: &Look, kind: Kind) -> El {
    let word = kind.word();
    let small = |label: &str, key: &str| Button::new(label).key(format!("{key}-{word}")).size(Size::Sm);
    let has = kind.of(&s.settings.hotkeys).is_some();
    let control = |c: &std::rc::Rc<iro_ui::Computed>| {
        let line = row().gap(px(c, "--iro-space-2")).items_center();
        if s.listening == Some(kind) {
            let press = words(c, "Press the new keys", "--iro-text-sm", "--iro-fg-2");
            let cancel = small("Cancel", "stop").variant(Variant::Ghost).on_press(stop_listening);
            return line.child(press).child(cancel.build(c));
        }
        let offer = offered(s, kind).map(|keys| offer(kind, keys).variant(Variant::Primary).build(c));
        let clear = small("Remove", "clear").variant(Variant::Ghost).on_press(move |s: &mut App| set(s, kind, None));
        let change = small(if has { "Change" } else { "Set" }, "change").on_press(move |s: &mut App| listen(s, kind));
        line.children(keycaps(s, c, kind)).children(offer).child(change.build(c)).children(has.then(|| clear.build(c)))
    };
    let item = setting(kind == Kind::Area, kind.name(), control).icon(icon_of(kind));
    let trouble = trouble(s, kind);
    item.description_more(move |_| {
        trouble.map_or_else(row, |trouble| words(look, trouble, "--iro-text-xs", "--iro-danger").wrap())
    })
    .build(look)
}

/// Says over the captures that hotkeys don't work, with what helps; nothing while they all do.
pub fn notice(s: &App, look: &Look) -> Option<El> {
    let taken: Vec<Kind> = Kind::ALL.into_iter().filter(|kind| trouble(s, *kind).is_some()).collect();
    let first = *taken.first()?;
    let names = format::list(&taken.iter().map(|kind| kind.name()).collect::<Vec<_>>());
    let by = trouble(s, first)?;
    let line = match taken.len() {
        1 => format!("The hotkey for {names} doesn't work. {by}"),
        _ => format!("The hotkeys for {names} don't work. {by}"),
    };
    let all = Button::new("Use free keys").key("offer-all").size(Size::Sm).on_press(|s: &mut App| {
        let free: Vec<_> =
            Kind::ALL.into_iter().filter_map(|kind| Some((kind, offered(s, kind)?.to_string()))).collect();
        free.into_iter().for_each(|(kind, keys)| set(s, kind, Some(keys)));
    });
    let change = Button::new("Hotkeys").key("to-hotkeys").size(Size::Sm).variant(Variant::Ghost);
    let change = change.on_press(|s: &mut App, _: &mut Tx| app::show(s, View::Settings));
    let free = taken.iter().any(|kind| offered(s, *kind).is_some());
    let actions = free.then_some(all).into_iter().chain([change]);
    Some(Notice::new(BannerTone::Warning, line).actions(actions).build(look))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn a_taken_hotkey_is_replaced_by_the_free_one_it_offers() {
        let mut s = fake::app();
        let taken = Standing::Taken { by: Some("Greenshot"), free: Some("ctrl+shift+1".into()) };
        s.standing = Some([taken, Standing::Works, Standing::Works, Standing::Works]);
        let mut rt = fake::window(s);
        rt.click_by_role("button", "Use free keys");
        assert_eq!(rt.state.settings.hotkeys.area.as_deref(), Some("ctrl+shift+1"));
    }

    #[test]
    fn keys_belong_to_one_capture() {
        let mut s = fake::app();
        s.listening = Some(Kind::Window);
        let area = s.settings.hotkeys.area.clone();
        heard(&mut s, area.clone());
        assert_eq!((s.settings.hotkeys.window, s.settings.hotkeys.area), (area, None));
        assert_eq!(s.listening, None);
    }
}
