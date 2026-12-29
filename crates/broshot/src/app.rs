//! App: what the window shows, and how its slow work runs: disks and pictures are read off the window's thread, and the
//! answers come back to the state.

// ── Imports ───────────────────────────────
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;

use broshot_core::settings::{self, Settings};
use iro_ui::rune::{AppHandle, KeyEvent, LaunchArgs, Tx, task};
use iro_ui::{Toast, ToastTone, Toasts};

use crate::capture::{self, Captures, Kind, Standings};
use crate::parts::room::Room;
use crate::parts::{fields, menu};
use crate::pictures::{self, Pictures};
use crate::reader::Reader;
use crate::shell::{curtain, leaving, page, text_menu};
use crate::system::pick::{self, Pick};
use crate::system::{edge, start};
use crate::{
    config, editor, folders, hotkeys, library, preferences, presets, release, settings_page, shots, update, viewer,
};

// ── Types ─────────────────────────────────
/// The pages the header switches between.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum View {
    #[default]
    Capture,
    Library,
    Settings,
}

/// A named state of the window, for a picture.
pub type Scene = (&'static str, fn(&mut App));

/// Everything the window shows.
pub struct App {
    pub jobs: Jobs,
    pub settings: Settings,
    pub saving: preferences::State,
    /// The window drew its own frame at start; a changed setting applies at the next one.
    pub own_frame: bool,
    /// The window is snapped to a part of the screen.
    pub snapped: bool,
    pub view: View,
    pub captures: Captures,
    /// How Windows took each hotkey; none before the first answer.
    pub standing: Option<Standings>,
    /// The hotkey that's being pressed anew: its capture, and its place among that one's.
    pub listening: Option<(Kind, usize)>,
    pub reader: Reader,
    pub shots: shots::State,
    pub library: library::State,
    /// The screenshot shown large, in the library's place.
    pub viewer: Option<viewer::State>,
    /// The screenshot being edited, in every page's place.
    pub editor: Option<editor::State>,
    pub presets: presets::State,
    pub folders: folders::State,
    pub settings_page: settings_page::State,
    pub pictures: Pictures,
    pub fields: fields::State,
    /// The right-click menu of a tile or a row.
    pub menu: Option<menu::State>,
    /// Where each page is scrolled to, so coming back finds it as it was.
    pub scrolled: page::Scrolled,
    /// The page just changed; it's scrolled at the next poll.
    pub arrived: bool,
    /// Whether the view runs at each step of a resize (`shell::view`).
    pub follows_size: Cell<bool>,
    pub room: Rc<Room>,
    pub update: update::State,
    /// A downloaded installer, waiting for the last screenshot to be saved.
    pub update_ready: Option<PathBuf>,
    pub toasts: Toasts,
    /// Where the header's right-click menu is open.
    pub window_menu: Option<(f32, f32)>,
    /// What was picked in a menu, done at the next poll: a menu can't reach the window.
    pub act: Option<Act>,
    /// How the window opens and closes.
    pub curtain: curtain::State,
    /// The right-click menu of a text field or of selected text.
    pub text_menu: Option<text_menu::State>,
    /// The question whether to end the app without a screenshot that isn't saved.
    pub leaving: leaving::State,
}

/// Something to do with the window at hand.
pub type Act = Box<dyn FnOnce(&mut App, &mut Tx)>;

/// Runs work off the window's thread. A window on made-up data (a scene, a test) has none, so nothing there touches the
/// disk.
#[derive(Clone, Default)]
pub struct Jobs(Option<Live>);

#[derive(Clone)]
struct Live {
    window: AppHandle<App>,
    /// Where the settings and the catalog are.
    dir: PathBuf,
}

// ── Public API ────────────────────────────
impl View {
    pub const PAGES: [View; 2] = [View::Capture, View::Library];
    pub const ALL: [View; 3] = [View::Capture, View::Library, View::Settings];

    pub fn name(self) -> &'static str {
        match self {
            View::Capture => "Capture",
            View::Library => "Library",
            View::Settings => "Settings",
        }
    }
}

/// Runs `work`. One that crashes, on a file no reader expects, ends as an error like any other: Rune only ends its thread's
/// task, and whoever waits for the answer would wait forever.
pub fn to_its_end<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err("An error in Broshot stopped it.".into()))
}

impl Jobs {
    pub fn new(window: AppHandle<App>, dir: PathBuf) -> Jobs {
        Jobs(Some(Live { window, dir }))
    }

    /// Runs `work` with the settings folder in the background, then `done` with its answer on the window's thread, also
    /// when `work` crashed.
    pub fn run<T: Send + 'static>(
        &self,
        name: &'static str,
        work: impl FnOnce(PathBuf) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut App, Result<T, String>, &mut Tx) + Send + 'static,
    ) {
        let Some(Live { window, dir }) = self.0.clone() else { return };
        let job = move || {
            let answer = to_its_end(|| work(dir));
            window.update(move |s, tx| done(s, answer, tx));
        };
        if let Err(error) = task::spawn(name, job) {
            eprintln!("broshot: can't start {name}: {error}");
        }
    }

    /// The window, for work that reports how far it is; `None` on made-up data.
    pub fn window(&self) -> Option<AppHandle<App>> {
        self.0.as_ref().map(|live| live.window.clone())
    }

    /// The folder with the settings; `None` on made-up data.
    pub fn dir(&self) -> Option<PathBuf> {
        self.0.as_ref().map(|live| live.dir.clone())
    }
}

impl App {
    pub fn new(jobs: Jobs, settings: Settings, own_frame: bool) -> App {
        App {
            pictures: Pictures::new(jobs.clone()),
            jobs,
            saving: preferences::State::of(&settings),
            settings,
            own_frame,
            snapped: false,
            view: View::default(),
            captures: Captures::default(),
            standing: None,
            listening: None,
            reader: Reader::default(),
            shots: shots::State::default(),
            library: library::State::default(),
            viewer: None,
            editor: None,
            presets: presets::State::default(),
            folders: folders::State::default(),
            settings_page: settings_page::State::default(),
            fields: fields::State::default(),
            menu: None,
            scrolled: page::Scrolled::default(),
            arrived: false,
            follows_size: Cell::new(true),
            room: Rc::default(),
            update: update::State::default(),
            update_ready: None,
            toasts: Toasts::default(),
            window_menu: None,
            act: None,
            curtain: curtain::State::default(),
            text_menu: None,
            leaving: leaving::State::default(),
        }
    }

    /// What the app does once it runs: starts to hear the hotkeys and to read, looks at the library's folders, clears old
    /// downloads and settles whether it starts with Windows.
    pub fn start(&mut self, tx: &mut Tx) {
        let Some(window) = self.jobs.window() else { return };
        let heard = window.clone();
        let tell = move |event| heard.update(move |s, tx| shots::heard(s, event, tx));
        match Captures::start(hotkeys::config(&self.settings), config::screen(), tell) {
            Ok(captures) => self.captures = captures,
            Err(why) => self.fail("Broshot can't take screenshots", why, tx),
        }
        let dir = self.jobs.dir().unwrap_or_default();
        self.reader = Reader::start(window, dir, &self.settings);
        library::look(self);
        let clean = |dir: PathBuf| {
            release::clean(&update::folder(&dir));
            Ok(())
        };
        self.jobs.run("clean up", clean, |_, _, _| {});
        let wanted = self.settings.preferences.start_with_system;
        self.jobs.run(
            "start entry",
            move |dir| {
                let choice = start::take_installer_choice(&dir);
                // The installer's box wins once; otherwise a wanted entry that got lost is put back, and none is removed.
                // The app works without it, and Settings says why when the user changes it.
                if choice.is_some() || wanted {
                    let _ = start::sync(choice.unwrap_or(wanted));
                }
                Ok(choice)
            },
            |s, choice, _| {
                if let Ok(Some(on)) = choice {
                    s.settings.preferences.start_with_system = on;
                }
            },
        );
    }

    /// The first-run question about the folder is answered, so the pages can show.
    pub fn ready(&self) -> bool {
        self.settings.library.ready
    }

    /// Says for a moment that something was done.
    pub fn done(&mut self, what: impl Into<String>, tx: &mut Tx) {
        self.toasts.show(Toast::new(what).tone(ToastTone::Success), tx.clock());
    }

    /// Says for a moment that something failed, and why.
    pub fn fail(&mut self, what: impl Into<String>, why: String, tx: &mut Tx) {
        self.toasts.show(Toast::new(what).description(why).tone(ToastTone::Error), tx.clock());
    }
}

/// Opens a page, scrolled as it was left. The one that's open goes back to its start: from a screenshot to the library.
pub fn show(s: &mut App, view: View) {
    if s.view == view || view != View::Library {
        viewer::close(s);
    }
    s.arrived |= s.view != view;
    s.view = view;
    hotkeys::stop_listening(s);
}

/// Does what was picked in the taskbar button's or the tray icon's menu. A capture leaves the window as it is.
pub fn do_pick(s: &mut App, pick: Pick, tx: &mut Tx) {
    match pick {
        Pick::Open => open(s),
        Pick::Take(kind) => s.captures.take(kind),
        Pick::Library | Pick::Settings => {
            open(s);
            if s.ready() {
                show(s, if pick == Pick::Library { View::Library } else { View::Settings });
            }
        }
        Pick::Folder => folders::open(s, s.settings.in_use().folder, tx),
        Pick::Quit => leaving::quit(s, tx),
    }
}

/// Broshot was started again while it runs: it does what that start asked for, or comes to the front.
pub fn started_again(s: &mut App, start: LaunchArgs, tx: &mut Tx) {
    let picked = pick::picked(start.args.into_iter().filter_map(|arg| arg.into_string().ok()));
    do_pick(s, picked.unwrap_or(Pick::Open), tx);
}

/// Brings the window to the front.
pub fn open(s: &mut App) {
    if let Some(window) = s.jobs.window() {
        curtain::stay(s);
        window.open();
    }
}

/// The window closed, however it was: without "Close to tray" that ends the app.
pub fn closed(s: &mut App, tx: &mut Tx) {
    curtain::closed(s);
    hotkeys::stop_listening(s);
    if s.settings.preferences.close_to_tray {
        preferences::save_now(s);
    } else {
        // `quitting` saves, as this app is over before a job would be.
        tx.quit();
    }
}

/// The app ends: waits for screenshots on their way to the disk, and saves a change made in the last moment. There's no
/// time left for a job, so it's done here.
pub fn quitting(s: &mut App, _: &mut Tx) {
    shots::decide(s);
    shots::wait_for_saves();
    if let (Some(settings), Some(live)) = (preferences::unsaved(s), &s.jobs.0)
        && let Err(error) = settings::save(&live.dir, settings)
    {
        eprintln!("broshot: {error}");
    }
}

/// The window came to the front, or left it.
pub fn focused(s: &mut App, front: bool, _: &mut Tx) {
    if front {
        library::look(s);
    } else {
        hotkeys::stop_listening(s);
    }
}

/// A key anywhere in the window, before anything that has the focus.
pub fn key(s: &mut App, event: &KeyEvent, tx: &mut Tx) -> bool {
    // An open menu or dialog has its own.
    if s.menu.is_some() || s.text_menu.is_some() || s.window_menu.is_some() || s.library.deleting.is_some() {
        return false;
    }
    if s.editor.is_some() { editor::key(s, event, tx) } else { viewer::key(s, event, tx) }
}

/// Runs after every event and whenever something's time is up; says whether the window changed.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let acted = s.act.take().map(|act| act(s, tx)).is_some();
    text_menu::poll(s, tx);
    menu::poll(s, tx);
    page::poll(s, tx);
    shots::poll(s, now, tx);
    let found = library::poll(s, now, tx);
    editor::poll(s, now, tx);
    let unmarked = viewer::poll(s, now, tx);
    let drawn = pictures::poll(s, now, tx);
    let opened = presets::poll(s);
    preferences::poll(s, now, tx);
    s.captures.follow(hotkeys::config(&s.settings));
    s.reader.follow(&s.settings);
    update::poll(s, now, tx);
    let left = leaving::poll(s, tx);
    let snapped = std::mem::replace(&mut s.snapped, s.own_frame && edge::snapped()) != s.snapped;
    let toasts = s.toasts.poll(now, tx);
    curtain::poll(s, now, tx) | acted | found | drawn | opened | left | snapped | toasts | unmarked
}

/// The font words are drawn with in a picture; it takes a moment to read, so once.
pub fn fonts() -> &'static broshot_core::text::Fonts {
    static FONTS: OnceLock<broshot_core::text::Fonts> = OnceLock::new();
    FONTS.get_or_init(|| crate::theme::fonts(600.0))
}

/// A capture asked for by a button in the window, which has to get out of the way first.
pub fn take(s: &mut App, kind: capture::Kind, tx: &mut Tx) {
    shots::take_from_window(s, kind, tx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crashed_job_still_answers() {
        let (tell, told) = std::sync::mpsc::channel();
        let work = || -> Result<(), String> { panic!("a file nobody can read") };
        task::spawn("crash", move || tell.send(to_its_end(work)).unwrap()).unwrap();
        let answer = told.recv_timeout(std::time::Duration::from_secs(5)).expect("the window hears of its end");
        assert_eq!(answer, Err("An error in Broshot stopped it.".into()));
        assert_eq!(to_its_end(|| Ok(7)), Ok(7));
    }
}
