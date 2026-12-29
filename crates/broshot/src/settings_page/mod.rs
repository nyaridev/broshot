//! Settings page: four named sections, one click away from each other; what people change most is in the first.

mod app;
mod capture;
mod saving;
mod search;

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, Icon, col, row};
use iro_ui::style::Look;
use iro_ui::{Tab, Tabs, icons};

use crate::app::{App, View};
use crate::shell::page;
use crate::theme::px;
use crate::{hotkeys, motion};

// ── State ─────────────────────────────────
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Screenshots,
    Saving,
    Search,
    App,
}

#[derive(Default)]
pub struct State {
    pub section: Section,
    /// The rule being typed.
    rule: search::Typed,
}

// ── Private helpers ───────────────────────
impl Section {
    const ALL: [Section; 4] = [Section::Screenshots, Section::Saving, Section::Search, Section::App];

    fn shown(self) -> (&'static str, &'static Icon) {
        match self {
            Section::Screenshots => ("Screenshots", &icons::KEYBOARD),
            Section::Saving => ("Saving", &icons::FOLDER),
            Section::Search => ("Search", &icons::SEARCH),
            Section::App => ("App", &icons::SLIDERS),
        }
    }
}

/// Another section opens, at its top.
fn turn(s: &mut App, section: Section) {
    if s.settings_page.section != section {
        s.settings_page.section = section;
        hotkeys::stop_listening(s);
        page::forget(s, View::Settings);
    }
}

// ── Public API ────────────────────────────
/// Opens Settings at `section`.
pub fn show(s: &mut App, section: Section) {
    turn(s, section);
    crate::app::show(s, View::Settings);
}

pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let now = s.settings_page.section;
    let tabs = Section::ALL.map(Section::shown).map(|(name, icon)| Tab::new(name, name).icon(icon));
    let tabs = Tabs::new("settings-tabs", &tabs, now.shown().0).label("Settings").on_pick(|s: &mut App, picked| {
        if let Some(section) = Section::ALL.into_iter().find(|section| section.shown().0 == picked) {
            turn(s, section);
        }
    });
    let cards = match now {
        Section::Screenshots => capture::cards(s, look),
        Section::Saving => saving::cards(s, look),
        Section::Search => search::cards(s, look),
        Section::App => app::cards(s, look),
    };
    // The sections stay in reach however far down one is.
    let head = col().w_full().max_w(page::COLUMN).child(tabs.build(look, layer).w_full());
    let head = row().w_full().justify_center().px(px(look, "--iro-space-4")).child(head);
    let inside = page::scrolling(s, look, View::Settings, page::COLUMN, px(look, "--iro-space-4"), cards);
    // With a scroll of its own for each, so none starts where another was left.
    let inside = motion::page(look, format!("section-{now:?}"), col().w_full().grow(1.0).min_h(0.0).child(inside));
    col().w_full().grow(1.0).min_h(0.0).child(head).child(inside)
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::Runtime;

    use super::*;
    use crate::fake;

    #[test]
    fn a_section_starts_at_its_top_and_the_page_where_it_was_left() {
        let mut rt = fake::window(App { view: View::Settings, ..fake::app() });
        rt.poll = Some(crate::app::poll);
        rt.set_viewport(crate::MIN_SIZE, 1.0);
        let at = |rt: &Runtime<App>| rt.state.scrolled.borrow().get(&View::Settings).copied().unwrap_or_default();
        let wait = |rt: &mut Runtime<App>| (0..5).for_each(|_| _ = rt.frame(0.2));
        wait(&mut rt);
        rt.update(|_, tx| tx.scroll_to_instant("page-Settings", 0.0, 120.0));
        wait(&mut rt);
        assert_eq!(at(&rt), 120.0);
        for page in ["Library", "Capture"] {
            rt.click_by_role("tab", page);
            wait(&mut rt);
        }
        rt.click("open-settings");
        wait(&mut rt);
        assert_eq!(at(&rt), 120.0, "as it was left");
        rt.click_by_role("tab", "Saving");
        wait(&mut rt);
        assert_eq!((rt.state.settings_page.section, at(&rt)), (Section::Saving, 0.0));
        let ([_, y, ..], _) = rt.presented("open-folder").expect("it's drawn");
        assert!(y > 100.0, "the first card shows: {y}");
    }

    #[test]
    fn a_notice_about_hotkeys_leads_to_them() {
        let mut s = fake::with_taken_hotkey();
        s.settings_page.section = Section::App;
        let mut rt = fake::window(s);
        rt.click("to-hotkeys");
        assert_eq!((rt.state.view, rt.state.settings_page.section), (View::Settings, Section::Screenshots));
    }
}
