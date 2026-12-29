//! Motion: how the app's own parts open, close and take each other's place, on the look's timings. With motion reduced in
//! the system nothing moves: they only fade.

// ── Imports ───────────────────────────────
use std::cell::Cell;

use iro_ui::paint::{anim, transition};
use iro_ui::rune::{Anim, Beat, Curve, El, Sequence, Spring, Transition, col};
use iro_ui::style::Look;

use crate::theme::part;

// ── Private helpers ───────────────────────
/// From nothing to whole in `duration` on the look's curve. Rune keeps such steps for good, so they're made once.
fn arrival(motion: Anim) -> Option<Sequence> {
    thread_local!(static MADE: Cell<Option<(f32, &'static [Beat])>> = const { Cell::new(None) });
    let Curve::Tween { duration, easing } = motion.curve else { return None };
    let made = MADE.get().filter(|(of, _)| *of == duration);
    let (_, beats) = made.unwrap_or_else(|| {
        let beats = vec![Beat::new(0.0).opacity(0.0), Beat::new(f64::from(duration)).easing(easing)];
        (duration, beats.leak())
    });
    MADE.set(Some((duration, beats)));
    Some(Sequence::new(beats))
}

// ── Public API ────────────────────────────
/// The look's own curve, as long as `token` says (`--iro-dur`).
pub fn curve(look: &Look, token: &str) -> Anim {
    let timing = format!("opacity var({token}) var(--iro-ease)");
    anim(transition(&part(look, "div", &[("transition", &timing)]).rest, "opacity"))
}

/// The whole window: what a change moves in it takes as long as the look's own parts do, and never bounces.
pub fn window(look: &Look, window: El) -> El {
    match curve(look, "--iro-dur").curve {
        Curve::Tween { duration, .. } => window.motion(Spring::new(duration, 0.0)),
        _ => window,
    }
}

/// `inside` unfolding to its height while it fades in, and folding away once it's gone. Draw it with nothing inside too:
/// Rune only animates what a click changes, and a fold that comes with its content is open from its first frame.
pub fn fold(look: &Look, key: impl Into<String>, inside: Option<El>) -> El {
    let motion = curve(look, "--iro-dur");
    let open = inside.is_some();
    let inside = inside.map(|inside| {
        let fade = Transition::opacity();
        col().w_full().transition(fade).transition_motion(motion, motion).child(inside).key("inside")
    });
    col().w_full().clip_y().animated_height_auto(open, motion).children(inside).key(key.into())
}

/// A line of a list that others can join and leave: it fades in where it belongs, and its room closes as it fades out. It
/// needs a `key` of its own, never its place, or the wrong one leaves.
pub fn line(look: &Look, key: impl Into<String>, line: El) -> El {
    let motion = curve(look, "--iro-dur");
    let leaves = Transition::opacity().hold_layout();
    col().w_full().clip_y().transition(leaves).transition_motion(motion, motion).child(line).key(key.into())
}

/// A page that takes another's place: the old one is gone quickly, then the new one rises a little as it fades in. Each
/// needs a `key` of its own, or its parts turn into the other's.
pub fn page(look: &Look, key: impl Into<String>, content: El) -> El {
    let rise = Transition::offset(0.0, 8.0).combined(Transition::opacity());
    let change = Transition::asymmetric(rise, Transition::none());
    content.transition(change).transition_motion(curve(look, "--iro-dur"), Anim::INSTANT).key(key.into())
}

/// `inside` in place of what was there under another `key`: it fades in without moving, and the old one is gone at once.
pub fn swap(look: &Look, key: impl Into<String>, inside: El) -> El {
    let change = Transition::asymmetric(Transition::opacity(), Transition::none());
    inside.transition(change).transition_motion(curve(look, "--iro-dur"), Anim::INSTANT).key(key.into())
}

/// Something that's new in its place fades in there. Typing changes a window at once in Rune, so this plays by itself instead
/// of as a transition.
pub fn arrive(look: &Look, content: El) -> El {
    match arrival(curve(look, "--iro-dur")) {
        Some(arrival) => content.transition(Transition::none()).sequence(arrival),
        None => content,
    }
}
