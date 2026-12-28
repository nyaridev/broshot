//! The window's own behavior, run without a window.

use broshot_core::settings::Theme;
use iro_ui::rune::{Key, KeyEvent, Runtime, TitlebarAction};

use super::*;
use crate::fake::{self, window};

#[test]
fn the_header_switches_pages_and_settings_goes_back() {
    let mut rt = window(fake::app());
    for (tab, view) in [("Library", View::Library), ("Presets", View::Presets), ("Capture", View::Capture)] {
        rt.click_by_role("tab", tab);
        assert_eq!(rt.state.view, view);
        rt.frame(0.3);
    }
    rt.click_by_role("button", "Settings");
    assert_eq!(rt.state.view, View::Settings);
    rt.frame(0.3);
    rt.click_by_role("button", "Settings");
    assert_eq!(rt.state.view, View::Capture);
}

#[test]
fn the_empty_header_moves_the_window_unless_windows_has_its_own_title_bar() {
    // Left and right of the pages.
    for (own_frame, x) in [(true, 250.0), (true, 800.0), (false, 250.0), (false, 800.0)] {
        let mut rt = window(App { own_frame, ..fake::app() });
        rt.pointer_move(x, 24.0);
        rt.pointer_down(x, 24.0);
        rt.pointer_move(x + 20.0, 24.0);
        assert_eq!(matches!(rt.take_titlebar_action(), Some(TitlebarAction::Drag)), own_frame, "at {x}");
    }
}

/// Where a part of the header is, from its left to its right edge.
fn across(rt: &Runtime<App>, key: &str) -> (f32, f32) {
    let ([x, _, width, _], _) = rt.presented(key).unwrap_or_else(|| panic!("no {key}"));
    (x, x + width)
}

#[test]
fn the_pages_stay_in_the_windows_middle() {
    for own_frame in [true, false] {
        let mut rt = window(App { own_frame, ..fake::app() });
        for width in [crate::MIN_SIZE.0, 1200.0, 2560.0] {
            rt.set_viewport((width, 800.0), 1.0);
            (0..3).for_each(|_| _ = rt.frame(0.1));
            let (left, right) = (across(&rt, "pages-Capture").0, across(&rt, "pages-Presets").1);
            assert!(((left + right) / 2.0 - width / 2.0).abs() < 0.6, "{width}: from {left} to {right}");
            let apart = across(&rt, "brand").1 < left && right < across(&rt, "open-settings").0;
            assert!(apart, "{width}: they overlap");
        }
    }
}

#[test]
fn a_right_click_on_the_header_opens_the_apps_own_menu() {
    let mut rt = window(fake::app());
    let open = |rt: &mut Runtime<App>| {
        rt.secondary_down(250.0, 24.0);
        rt.secondary_up(250.0, 24.0);
        rt.frame(0.1);
    };
    open(&mut rt);
    assert_eq!(rt.state.window_menu, Some((250.0, 24.0)));
    assert_eq!(rt.take_window_menu(), None, "Windows' own menu stays away");
    rt.click_by_role("menuitem", "Library");
    rt.frame(0.1);
    assert!(rt.state.view == View::Library && rt.state.window_menu.is_none());
    open(&mut rt);
    rt.click_by_role("menuitem", "Minimize");
    assert!(rt.state.act.is_some());
}

#[test]
fn a_change_in_settings_shows_at_once_and_is_saved_once_it_settled() {
    let mut rt = window(App { view: View::Settings, ..fake::app() });
    rt.poll = Some(crate::app::poll);
    // Tall enough for every card.
    rt.set_viewport((1100.0, 2400.0), 1.0);
    rt.frame(0.1);
    rt.click_by_role("radio", "Dark");
    rt.frame(0.1);
    assert_eq!(rt.state.settings.look.theme, Theme::Dark);
    assert!(crate::preferences::unsaved(&rt.state).is_some(), "more may change yet");
    rt.frame(1.0);
    assert!(crate::preferences::unsaved(&rt.state).is_none());
}

#[test]
fn what_is_typed_for_a_preset_is_taken_over() {
    let mut rt = window(App { view: View::Presets, ..fake::app() });
    rt.poll = Some(crate::app::poll);
    rt.click_by_role("button", "Invoices");
    rt.frame(0.1);
    rt.frame(0.1);
    rt.update(|_, tx| tx.focus("preset-name", true));
    rt.frame(0.1);
    rt.key(KeyEvent::from(Key::End));
    rt.key(KeyEvent::from(Key::Text(" 2".into())));
    rt.frame(0.1);
    assert_eq!(rt.state.settings.presets[1].name, "Invoices 2");
    assert_eq!(rt.state.settings.presets[0].name, "Screenshots");
}

#[test]
fn later_hides_the_update() {
    let mut s = fake::app();
    (s.update.can_update, s.update.latest) = (true, Some("9.1.0".into()));
    let mut rt = window(s);
    rt.click_by_role("button", "Later");
    assert_eq!(rt.state.update.offered(), None);
}

#[test]
fn what_couldnt_be_saved_can_be_tried_again() {
    let mut rt = window(fake::with_lost());
    rt.click_by_role("button", "Try again");
    assert!(rt.state.shots.lost.is_empty());
    assert!(rt.state.shots.busy(), "it's on its way");
}
