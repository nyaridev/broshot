//! The viewer's own behavior, run without a window.

use iro_ui::rune::{Key, KeyEvent};

use super::*;
use crate::app;
use crate::fake::{self, window};

fn press(s: &mut App, key: Key, tx: &mut Tx) -> bool {
    app::key(s, &KeyEvent::from(key), tx)
}

#[test]
fn the_arrows_go_through_what_the_library_shows_and_escape_goes_back() {
    let mut rt = window(fake::viewer(0, false));
    let now = |s: &App| s.viewer.as_ref().map(|viewer| viewer.id);
    rt.update(|s, tx| assert!(press(s, Key::Right, tx)));
    assert_eq!(now(&rt.state), Some(2));
    rt.update(|s, tx| _ = press(s, Key::Left, tx));
    rt.update(|s, tx| _ = press(s, Key::Left, tx));
    assert_eq!(now(&rt.state), Some(1), "the first one stays");
    rt.update(|s, tx| _ = press(s, Key::Escape, tx));
    assert_eq!(now(&rt.state), None);
    rt.update(|s, tx| assert!(!press(s, Key::Right, tx), "the library has the keys again"));
}

#[test]
fn an_object_picked_beside_the_picture_shows_its_box() {
    let mut rt = window(fake::viewer(2, false));
    rt.click_by_role("button", "violet background");
    let viewer = rt.state.viewer.as_ref().unwrap();
    assert!(viewer.boxes);
    assert_eq!(viewer.lit, Some(0));
    rt.frame(0.1);
    rt.click_by_role("button", "Objects");
    assert!(!rt.state.viewer.as_ref().unwrap().boxes);
}

#[test]
fn the_text_on_a_picture_can_be_selected_and_copied() {
    let mut rt = window(fake::viewer(0, false));
    rt.frame(0.5);
    rt.update(|_, tx| tx.select_all_text("picture-text"));
    rt.frame(0.1);
    let selected = rt.selected_text().unwrap_or_default();
    assert!(selected.contains("Faktura za projekt strony"), "{selected:?}");
}

#[test]
fn the_next_one_shows_after_a_deleted_one() {
    let mut s = fake::viewer(0, false);
    gone(&mut s, 1);
    assert_eq!(s.viewer.as_ref().map(|viewer| viewer.id), Some(2));
    let last = s.library.found().last().unwrap().id;
    open(&mut s, last);
    gone(&mut s, last);
    assert_eq!(s.viewer.as_ref().map(|viewer| viewer.id), Some(last - 1));
}

fn lines(s: &App) -> usize {
    s.viewer.as_ref().and_then(|viewer| viewer.reading.as_ref()).map_or(0, |reading| reading.lines.len())
}

#[test]
fn text_shows_as_it_is_read_and_never_goes_back() {
    let mut rt = window(fake::half_read());
    let (some, all) = (lines(&rt.state), fake::so_far(9).lines.len());
    assert!(some > 0 && some < all);
    assert!(is_reading(&rt.state, 1));
    // The reading began anew, for something that couldn't wait: what's there stays until there's more.
    for step in [0, 1] {
        rt.update(|s, tx| reads(s, 1, fake::so_far(step).into(), tx));
        assert_eq!(lines(&rt.state), some);
    }
    rt.update(|s, tx| reads(s, 1, fake::so_far(3).into(), tx));
    assert!(lines(&rt.state) > some);
    rt.update(|s, tx| reads(s, 2, fake::so_far(0).into(), tx));
    assert!(lines(&rt.state) > some, "that was about another one");

    // The catalog has nothing of it before the end, and what it has then is all of it.
    rt.update(|s, tx| s.viewer.as_mut().unwrap().take(None, false, tx));
    assert!(lines(&rt.state) > some && is_reading(&rt.state, 1));
    rt.update(|s, tx| s.viewer.as_mut().unwrap().finish(fake::so_far(9), tx));
    assert!(lines(&rt.state) == all && !is_reading(&rt.state, 1));
    rt.update(|s, tx| reads(s, 1, fake::so_far(1).into(), tx));
    assert_eq!(lines(&rt.state), all, "a word that comes late changes nothing");
    // The marks on it go by themselves.
    assert!(rt.state.viewer.as_ref().unwrap().marked.is_some());
    rt.update(|s, tx| assert!(!poll(s, tx.clock(), tx), "not at once"));
    rt.update(|s, tx| assert!(poll(s, tx.clock() + MARKED, tx)));
    assert!(rt.state.viewer.as_ref().unwrap().marked.is_none());
}

#[test]
fn a_reading_that_failed_leaves_nothing_half_done() {
    let mut rt = window(fake::half_read());
    rt.update(|s, tx| s.viewer.as_mut().unwrap().take(None, true, tx));
    assert_eq!(lines(&rt.state), 0);
    assert!(!is_reading(&rt.state, 1));
}

#[test]
fn text_is_copied_only_when_all_of_it_is_read() {
    let mut rt = window(fake::half_read());
    rt.frame(0.1);
    rt.click("copy-text");
    assert!(crate::library::copies(&rt.state, 1), "it waits");
    rt.update(|s, _| crate::library::was_read(s, 2));
    assert!(crate::library::copies(&rt.state, 1), "another one was read");
    rt.update(|s, _| crate::library::was_read(s, 1));
    assert!(!crate::library::copies(&rt.state, 1), "now it's copied");
}
