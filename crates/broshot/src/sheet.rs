//! Sheet: rules over iro-ui's clean style for the dialog that changes a preset, mixed from its tokens only. That form is
//! full of fields and choices, which clean leaves nearly one color with the dialog and the page. In it whatever can be
//! pressed or typed in has an edge of at least 3:1 and a fill of its own, and the picked choice has the accent. Everything
//! else in the app is plain clean.

// ── Imports ───────────────────────────────
use iro_ui::style::Ps;
use iro_ui::style::sheet::{C, Co, D, K, Layer, Rule, S, Sheet, St};

// ── Private helpers ───────────────────────
/// A rule for the class `$name` with these conditions; `$spec` ranks it among the others here.
macro_rules! rule {
    ($spec:literal, $name:literal, $conds:expr, [$($prop:literal: $value:literal),+ $(,)?]) => {
        Rule {
            sels: &[S {
                spec: $spec,
                steps: &[St { comb: C::None, c: Co { names: &[$name], conds: $conds, pseudo: None } }],
            }],
            decls: &[$(D($prop, $value, false)),+],
            at: &[],
        }
    };
}

/// A switch that's off.
const OFF: K = K::Not(&[Co { names: &[], conds: &[K::Attr("data-checked", None)], pseudo: None }]);

// ── The rules ─────────────────────────────
/// The dialog's rules, for `Settings::sheet`.
pub const SHEET: Sheet = Sheet(&[(Layer::Unlayered, RULES)]);

static RULES: &[Rule] = &[
    rule!(100, "iro-root", &[], [
        "--iro-edge": "color-mix(in oklab, var(--iro-fg) 45%, var(--iro-bg))",
        "--iro-edge-hover": "color-mix(in oklab, var(--iro-fg) 70%, var(--iro-bg))",
        "--iro-toggle-edge": "var(--iro-edge)",
        "--iro-switch-edge-hover": "var(--iro-edge-hover)",
        "--iro-dialog-foot-fill": "var(--iro-dialog-fill)",
        "--iro-field": "color-mix(in oklab, var(--iro-fg) 3%, var(--iro-bg))",
        "--iro-field-hover": "color-mix(in oklab, var(--iro-fg) 8%, var(--iro-bg))",
    ]),
    // Each layer is lighter than the one under it, and a field lighter than the dialog it's in.
    rule!(200, "iro-root", &[K::Attr("data-iro-theme", Some("dark"))], [
        "--iro-edge": "color-mix(in oklab, var(--iro-fg) 52%, var(--iro-bg))",
        "--iro-surface-3": "color-mix(in oklab, var(--iro-fg) 13%, var(--iro-bg))",
        "--iro-dialog-fill": "color-mix(in oklab, var(--iro-fg) 9%, var(--iro-bg))",
        "--iro-field": "color-mix(in oklab, var(--iro-fg) 14%, var(--iro-bg))",
        "--iro-field-hover": "color-mix(in oklab, var(--iro-fg) 20%, var(--iro-bg))",
    ]),
    rule!(100, "iro-switch", &[OFF], [
        "border-top-color": "var(--iro-toggle-edge)",
        "border-right-color": "var(--iro-toggle-edge)",
        "border-bottom-color": "var(--iro-toggle-edge)",
        "border-left-color": "var(--iro-toggle-edge)",
    ]),
    rule!(200, "iro-switch", &[OFF, K::State(Ps::Hover)], [
        "border-top-color": "var(--iro-switch-edge-hover)",
        "border-right-color": "var(--iro-switch-edge-hover)",
        "border-bottom-color": "var(--iro-switch-edge-hover)",
        "border-left-color": "var(--iro-switch-edge-hover)",
    ]),
    rule!(100, "iro-segmented", &[], [
        "background-color": "var(--iro-field)",
        "box-shadow": "inset 0 0 0 1px var(--iro-edge)",
    ]),
    rule!(100, "iro-segmented-thumb", &[], ["background-color": "var(--iro-accent)", "box-shadow": "none"]),
    rule!(100, "iro-segmented-option", &[], ["color": "var(--iro-fg-2)"]),
    rule!(200, "iro-segmented-option", &[K::State(Ps::Hover)], ["color": "var(--iro-fg)"]),
    rule!(300, "iro-segmented-option", &[K::Attr("data-checked", None)], ["color": "var(--iro-on-accent)"]),
];
