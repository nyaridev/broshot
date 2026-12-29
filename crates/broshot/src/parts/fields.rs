//! Fields: lists to pick from and numbers to type. The open and half-typed state of each is kept by its key, so a page
//! only says what they show and what a change does.

// ── Imports ───────────────────────────────
use std::collections::HashMap;

use iro_ui::headless::{NumberFieldState, SelectState};
use iro_ui::rune::{El, Key, KeyEvent, Tx, el, row, text};
use iro_ui::{NumberField, SelectOption, SingleSelect, Within};

use crate::app::App;
use crate::theme::{face, px, words};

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

/// `field`, a built number field, with `unit` right after its number, where iro-ui has it at the other end by the steppers.
pub fn with_unit(within: &impl Within, field: El, number: u32, unit: &str) -> El {
    let digits = [("font-family", "var(--iro-font-mono)"), ("font-size", "var(--iro-text-sm)")];
    // The number once more, unseen, takes the room it has in the field.
    let number = text(number.to_string()).font(face(within, &digits)).opacity(0.0);
    let after = row().absolute(0.0, 0.0).h_frac(1.0).pl(px(within, "--iro-stepper-inset")).items_center();
    let after = after.gap(px(within, "--iro-space-1") * 1.5).child(number);
    let after = after.child(words(within, unit, "--iro-text-xs", "--iro-fg-3")).inert().a11y_hidden();
    el().w(NUMBER).child(field.w_full()).child(after)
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
