//! Sheet: rules over iro-ui's clean style for the dialog that changes a preset, mixed from its tokens only. It has the
//! page's own background, and what can be typed in or picked is a shade lighter, with clean's quiet edges. Everything else in
//! the app is plain clean.

// ── Imports ───────────────────────────────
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

// ── The rules ─────────────────────────────
/// The dialog's rules, for `Settings::sheet`.
pub const SHEET: Sheet = Sheet(&[(Layer::Unlayered, RULES)]);

static RULES: &[Rule] = &[
    rule!(100, "iro-root", &[], [
        "--iro-dialog-fill": "var(--iro-bg)",
        "--iro-dialog-foot-fill": "var(--iro-bg)",
        "--iro-field": "color-mix(in oklab, var(--iro-fg) 4%, var(--iro-bg))",
        "--iro-field-hover": "color-mix(in oklab, var(--iro-fg) 7%, var(--iro-bg))",
    ]),
    // The same step is seen less on a dark ground.
    rule!(200, "iro-root", &[K::Attr("data-iro-theme", Some("dark"))], [
        "--iro-field": "color-mix(in oklab, var(--iro-fg) 11%, var(--iro-bg))",
        "--iro-field-hover": "color-mix(in oklab, var(--iro-fg) 16%, var(--iro-bg))",
    ]),
    rule!(100, "iro-segmented", &[], ["background-color": "var(--iro-field)"]),
];
