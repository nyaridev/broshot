//! Wake: the times the app asks to be polled again, one for each thing that waits. Asking again moves that one; a plain
//! `Tx::wake_after` would add another at every poll meanwhile, and the polls would multiply.

// ── Imports ───────────────────────────────
use std::time::Duration;

use iro_ui::rune::{Tx, WakeKey};

// ── Types ─────────────────────────────────
#[derive(Clone, Copy)]
pub enum Wake {
    Capture,
    Card,
    Editor,
    Library,
    Pictures,
    Preferences,
    Snapped,
    Update,
    Viewer,
}

// ── Public API ────────────────────────────
impl Wake {
    /// Polls again in `seconds`.
    pub fn after(self, tx: &mut Tx, seconds: f64) {
        tx.wake_after_key(WakeKey::new(self as u64), Duration::from_secs_f64(seconds.max(0.0)));
    }
}
