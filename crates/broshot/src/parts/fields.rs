//! Fields: lists to pick from, numbers to type, a link with its button, and choices to switch on and off. The open and
//! half-typed state of each is kept by its key, so a page only says what they show and what a change does.

// ── Imports ───────────────────────────────
use std::collections::HashMap;

use iro_ui::headless::{NumberFieldState, SelectState};
use iro_ui::rune::{El, Icon, Key, KeyEvent, Tx, el, row};
use iro_ui::style::Look;
use iro_ui::{Chip, NumberField, SelectOption, SingleSelect, tooltip};

use crate::app::App;
use crate::theme::px;

// ── Constants ─────────────────────────────
/// The width of a number's field.
pub const NUMBER: f32 = 150.0;

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct State {
    selects: HashMap<&'static str, SelectState>,
    numbers: HashMap<&'static str, NumberFieldState>,
    /// What one that was never touched has.
    select: SelectState,
    number: NumberFieldState,
}

/// One of several choices that are each on or off.
pub struct Toggle {
    pub label: &'static str,
    pub icon: &'static Icon,
    /// What it is, on hover.
    pub about: &'static str,
    pub count: Option<usize>,
    pub on: bool,
}

// ── Public API ────────────────────────────
/// A list to pick one of, keyed `key`.
pub fn select<'a>(
    s: &'a App,
    key: &'static str,
    options: &'a [SelectOption],
    value: &'a str,
    pick: impl Fn(&mut App, &str) + Clone + 'static,
) -> SingleSelect<'a> {
    let state = s.fields.selects.get(key).unwrap_or(&s.fields.select);
    SingleSelect::new(key, options, state).value(Some(value)).on_choose(
        move |s: &mut App| s.fields.selects.entry(key).or_default(),
        move |s: &mut App, value, _| pick(s, value),
    )
}

/// A number from `least` to `most`, keyed `key`; an emptied field keeps the number it had.
pub fn decimal<'a>(
    s: &'a App,
    key: &'static str,
    label: &str,
    value: f64,
    [least, most]: [f64; 2],
    change: impl Fn(&mut App, f64) + 'static,
) -> NumberField<'a> {
    let state = s.fields.numbers.get(key).unwrap_or(&s.fields.number);
    NumberField::new(key, state).label(label).value(Some(value)).range(least, most).on_change(
        move |s: &mut App| s.fields.numbers.entry(key).or_default(),
        move |s: &mut App, value: Option<f64>| {
            if let Some(value) = value {
                change(s, value.clamp(least, most));
            }
        },
    )
}

/// The same for whole numbers.
pub fn number<'a>(
    s: &'a App,
    key: &'static str,
    label: &str,
    value: u32,
    range: [u32; 2],
    change: impl Fn(&mut App, u32) + 'static,
) -> NumberField<'a> {
    decimal(s, key, label, value.into(), range.map(f64::from), move |s, value| change(s, value.round() as u32))
}

/// `field`, a built text field, with `act` on Enter.
pub fn on_enter(field: El, act: impl Fn(&mut App) + 'static) -> El {
    // The input inside keeps its keys to itself, so they're heard on the way in.
    field.on_key_preview(move |s: &mut App, key: &KeyEvent, _: &mut Tx| {
        let entered = key.key == Key::Enter;
        if entered {
            act(s);
        }
        entered
    })
}

/// The choices beside each other, wrapping; `change` hears the label of the one that was pressed.
pub fn toggles(
    look: &Look,
    key: &str,
    label: &str,
    locked: bool,
    options: impl IntoIterator<Item = Toggle>,
    change: impl Fn(&mut App, &'static str) + Clone + 'static,
) -> El {
    let chips = options.into_iter().map(|option| {
        let mut chip = Chip::new(option.label).key(format!("{key}-{}", option.label)).icon(option.icon);
        if let Some(count) = option.count {
            chip = chip.count(count);
        }
        let (label, change) = (option.label, change.clone());
        let chip = chip.selected(option.on).on_press(move |s: &mut App| change(s, label));
        tooltip(chip.build(look), option.about)
    });
    let chips = row().flex_wrap().gap(px(look, "--iro-space-2")).role("group").label(label).children(chips);
    if locked { el().opacity(0.5).inert().child(chips) } else { chips }
}
