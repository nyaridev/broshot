//! The library page's own behavior, run without a window.

use super::*;
use crate::fake::{self, window};

#[test]
fn a_filter_and_a_search_narrow_it_together() {
    let mut s = fake::library();
    s.library.app = Some("Firefox".into());
    assert!(s.library.find());
    assert_eq!(s.library.found().count(), 2);
    s.library.pretend_search("zl");
    s.library.find();
    assert!(s.library.found().all(|entry| entry.app == "Firefox"));
    assert!(!s.library.find(), "nothing new was asked");
}

#[test]
fn a_filter_by_what_is_gone_lets_go() {
    let mut s = fake::library();
    s.library.tag = Some("holiday".into());
    let shelf = std::mem::take(&mut s.library.shelf);
    s.library.put(shelf);
    assert_eq!(s.library.tag, None);
    assert!(s.library.found().count() > 0);
}

#[test]
fn a_press_opens_a_screenshot_and_back_finds_the_library() {
    let mut rt = window(fake::library());
    rt.click_by_role("button", "Open Invoice 2026/118");
    assert_eq!(rt.state.viewer.as_ref().map(|viewer| viewer.id), Some(1));
    rt.frame(0.5);
    rt.click_by_role("button", "Back to the library");
    assert!(rt.state.viewer.is_none());
}

#[test]
fn deleting_asks_first_and_uses_the_trash() {
    let mut rt = window(fake::library());
    rt.update(|s, _| s.library.deleting = Some(2));
    rt.frame(0.1);
    rt.click_by_role("button", "Cancel");
    rt.frame(0.5);
    assert!(rt.take_trash_requests().is_empty());
    rt.update(|s, _| s.library.deleting = Some(2));
    rt.frame(0.5);
    rt.click_by_role("button", "Delete");
    rt.frame(0.1);
    let asked = rt.take_trash_requests();
    assert_eq!(asked.len(), 1);
}

#[test]
fn today_starts_at_midnight() {
    let today = When::Today.since().unwrap();
    let now = Local::now().timestamp();
    assert!(today <= now && now - today < 25 * 3600);
    assert_eq!(When::Any.since(), None);
}
