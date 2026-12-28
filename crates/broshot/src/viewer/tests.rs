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
    rt.click_by_role("button", "red boat");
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
