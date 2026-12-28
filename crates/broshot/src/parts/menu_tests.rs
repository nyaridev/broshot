//! The right-click menu, run without a window.

use iro_ui::rune::{Key, KeyEvent, Runtime};

use super::*;
use crate::fake::{self, focused, window};

fn turn(rt: &mut Runtime<App>) {
    for _ in 0..3 {
        rt.update(poll);
        rt.frame(0.1);
    }
}

#[test]
fn the_focus_returns_to_what_had_it() {
    let mut rt = window(fake::library());
    rt.update(|_, tx| tx.focus("open-1", true));
    turn(&mut rt);
    assert_eq!(focused(&mut rt).as_deref(), Some("open-1"), "it takes the focus");
    rt.key(KeyEvent::from(Key::ContextMenu));
    turn(&mut rt);
    assert!(rt.state.menu.is_some());
    rt.key(KeyEvent::from(Key::Escape));
    turn(&mut rt);
    assert!(rt.state.menu.is_none());
    assert_eq!(focused(&mut rt).as_deref(), Some("open-1"));
}

#[test]
fn a_pick_is_done_after_the_menu_closed() {
    let mut s = fake::library();
    s.menu = Some(State::pretend(&s, 3, (300.0, 300.0)));
    let mut rt = window(s);
    rt.click_by_role("menuitem", "Open");
    turn(&mut rt);
    assert!(rt.state.menu.is_none());
    assert_eq!(rt.state.viewer.as_ref().map(|viewer| viewer.id), Some(3));
}
