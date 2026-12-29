//! Capture: takes the screenshots. It has a thread of its own that hears the hotkeys and shows the frozen screen, apart
//! from the app's window, so a busy window never holds up a capture and the tray needs no window at all.

mod duplicate;
pub mod keys;
mod overlay;
pub mod pace;
mod paint;
mod screens;
mod select;
mod windows;

// ── Imports ───────────────────────────────
use std::cell::RefCell;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use broshot_core::layers::upright;
use broshot_core::names::Shot;
use broshot_core::settings::{self, Hotkeys, Theme};
use broshot_core::{Area, Picture};
use chrono::Local;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::Ime::ImmDisableIME;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetCursorPos, KillTimer, MSG, PM_NOREMOVE, PM_REMOVE, PeekMessageW, PostThreadMessageW,
    SPI_GETCLIENTAREAANIMATION, SetTimer, SystemParametersInfoW, TranslateMessage, WM_APP, WM_HOTKEY, WM_QUIT,
    WM_TIMER,
};

pub use keys::{Heard, Kind, Standing, Standings, caps};
use overlay::{Overlay, Picked, Stage};
use pace::Pace;
use paint::{Ink, Paint};
use screens::Frozen;
use select::Select;
use windows::{Named, Window};

use crate::system::taskbar_icon;

// ── Types ─────────────────────────────────
/// What the thread goes by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub capture: settings::Capture,
    /// None leaves every hotkey alone, for tests.
    pub hotkeys: Option<Hotkeys>,
    pub theme: Theme,
}

/// A screenshot as it was taken.
pub struct Taken {
    pub picture: Picture,
    pub shot: Shot,
    /// The area of the desktop, when it was selected by hand.
    pub selected: Option<Area>,
}

pub enum Event {
    Taken(Box<Taken>),
    /// The user changed their mind.
    Cancelled,
    Failed(String),
    /// How it went with the hotkeys.
    Hotkeys(Standings),
    /// What was pressed for a new hotkey.
    Heard(Heard),
}

enum Ask {
    Config(Box<Config>),
    /// Whether Broshot's own window is there and has to be left out.
    Take(Kind, bool),
    Listen(bool),
}

/// The way to the capture thread; clones share it. A window on made-up data has none.
#[derive(Clone, Default)]
pub struct Captures(Option<Arc<Live>>);

struct Live {
    asks: Mutex<Sender<Ask>>,
    thread: u32,
    /// What it was last told to go by.
    config: Mutex<Config>,
}

/// What the thread has at hand.
struct Work {
    tell: Box<dyn Fn(Event)>,
    config: Config,
    /// The colors and the font, and whether they're the dark ones.
    ink: (bool, Ink),
    /// A picture to take in place of the real screen, for tests.
    pretend: Option<PathBuf>,
    /// The capture that waits for its delay, and the timer.
    waiting: Option<(Kind, usize)>,
    listener: Option<keys::Listener>,
    /// The selection that's open: what's on it and where that is.
    open: Option<Open>,
}

struct Open {
    overlay: Overlay,
    windows: Vec<Window>,
    at: (i32, i32),
}

thread_local! {
    static WORK: RefCell<Option<Work>> = const { RefCell::new(None) };
}

// ── The thread ────────────────────────────
fn is_dark(theme: Theme) -> bool {
    match theme {
        Theme::System => taskbar_icon::apps_are_dark(),
        Theme::Light => false,
        Theme::Dark => true,
    }
}

fn ink_for(theme: Theme) -> (bool, Ink) {
    let dark = is_dark(theme);
    (dark, Ink::new(dark))
}

/// Whether Windows is told to move as little as it can.
fn is_still() -> bool {
    let mut moves = 1_i32;
    // SAFETY: the answer is a number of four bytes, a local that outlives the call.
    let known = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut moves).cast(), 0) };
    known != 0 && moves == 0
}

impl Work {
    fn tell_taken(&self, bgr: &Picture, inside: Area, named: Named, selected: Option<Area>) {
        let Some(picture) = bgr.crop(inside).map(upright) else {
            return (self.tell)(Event::Failed("There's nothing in that area.".into()));
        };
        let (width, height) = (picture.width, picture.height);
        let shot = Shot { taken: Local::now(), app: named.app, title: named.title, width, height };
        (self.tell)(Event::Taken(Box::new(Taken { picture, shot, selected })));
    }

    fn freeze(&self, without_us: bool) -> Result<(Frozen, Vec<Window>), String> {
        match &self.pretend {
            Some(picture) => Ok((Frozen::pretend(Picture::read(picture)?), Vec::new())),
            None => {
                let _out = without_us.then(windows::leave_us_out);
                Ok((screens::freeze(self.config.capture.pointer)?, windows::all()))
            }
        }
    }

    /// Takes a screenshot now, or opens the selection for it.
    fn take(&mut self, kind: Kind, without_us: bool) {
        // One selection at a time: its own screen would be frozen over it.
        if self.open.is_some() {
            return;
        }
        pace::hurry(true);
        overlay::clear();
        let (frozen, windows) = match self.freeze(without_us) {
            Ok(frozen) => frozen,
            Err(why) => return (self.tell)(Event::Failed(why)),
        };
        let mut at = POINT::default();
        // SAFETY: a local that outlives the call.
        unsafe { GetCursorPos(&mut at) };
        let pointer = (at.x - frozen.at.0, at.y - frozen.at.1);
        let screens: Vec<Area> = frozen.screens.iter().map(|screen| frozen.inside(screen.area)).collect();
        let last = self.config.capture.last.filter(|_| kind == Kind::Again).map(|area| frozen.inside(area));
        if let Some(inside) = last.and_then(|area| area.within(frozen.picture.area())) {
            let area = Area { x: inside.x + frozen.at.0, y: inside.y + frozen.at.1, ..inside };
            return self.tell_taken(&frozen.picture, inside, windows::shown_in(&windows, area), None);
        }
        let shown = windows.iter().map(|window| frozen.inside(window.area)).collect();
        let windows_only = kind == Kind::Window;
        let select = Select { windows_only, screens, windows: shown, pointer, from: None };
        if kind == Kind::Screen {
            let inside = if self.config.capture.all_screens { frozen.picture.area() } else { select.screen() };
            let area = Area { x: inside.x + frozen.at.0, y: inside.y + frozen.at.1, ..inside };
            return self.tell_taken(&frozen.picture, inside, windows::filling(&windows, area), None);
        }
        let rate = frozen.screens.iter().map(|screen| screen.rate).max().unwrap_or(1);
        let (at, frame) = (frozen.at, Duration::from_secs(1) / rate);
        let scales = frozen.screens.iter().map(|screen| screen.scale).collect();
        if is_dark(self.config.theme) != self.ink.0 {
            self.ink = ink_for(self.config.theme);
        }
        let mut ink = self.ink.1.clone();
        ink.guides = self.config.capture.guides;
        let paint = Paint::new(frozen.picture, ink);
        match Overlay::open(paint, select, Stage { scales, at, frame, fades: !is_still() }) {
            Ok(overlay) => self.open = Some(Open { overlay, windows, at }),
            Err(why) => (self.tell)(Event::Failed(why)),
        }
    }

    /// Takes a screenshot after the delay that's set.
    fn ask(&mut self, kind: Kind, without_us: bool) {
        self.forget_wait();
        match self.config.capture.delay {
            0 => self.take(kind, without_us),
            // SAFETY: a timer of this thread, without a window.
            seconds => self.waiting = Some((kind, unsafe { SetTimer(null_mut(), 0, seconds * 1000, None) })),
        }
    }

    fn forget_wait(&mut self) -> Option<Kind> {
        let (kind, timer) = self.waiting.take()?;
        // SAFETY: the timer `ask` started on this thread.
        unsafe { KillTimer(null_mut(), timer) };
        Some(kind)
    }

    fn use_config(&mut self, config: Config) {
        let changed = config.hotkeys != self.config.hotkeys;
        self.config = config;
        if changed {
            self.use_hotkeys();
        }
    }

    fn use_hotkeys(&self) {
        if let Some(hotkeys) = self.config.hotkeys.as_ref().filter(|_| self.listener.is_none()) {
            (self.tell)(Event::Hotkeys(keys::apply(hotkeys)));
        }
    }

    fn listen(&mut self, on: bool) {
        if !on {
            self.listener = None;
            return self.use_hotkeys();
        }
        // It goes on for another hotkey: a second listener would lose its ear when the first one goes.
        if self.listener.is_some() {
            return;
        }
        // Its own hotkeys would be taken before the listener hears them.
        keys::release();
        self.listener = keys::Listener::start(move |keys| {
            WORK.with(|work| {
                // The hook runs while the thread waits for messages, so nothing else has it.
                if let Ok(work) = work.try_borrow()
                    && let Some(work) = &*work
                {
                    (work.tell)(Event::Heard(keys));
                }
            });
        });
        if self.listener.is_none() {
            (self.tell)(Event::Heard(Heard::Cancel));
        }
    }

    /// The selection ended, with something picked or without.
    fn close(&mut self, picked: Option<Picked>) {
        let Some(open) = self.open.take() else { return };
        let to_picture = |area: Area| Area { x: area.x - open.at.0, y: area.y - open.at.1, ..area };
        let window = match picked {
            Some(Picked::Window(at)) => Some(at),
            _ => None,
        };
        let taken = match picked {
            Some(Picked::Area(area)) => Some(area),
            Some(Picked::Window(at)) => Some(to_picture(open.windows[at].area)),
            None => None,
        };
        // First the screenshot, then what's left on the screen.
        open.overlay.look(|bgr| {
            let Some(inside) = taken.and_then(|area| area.within(bgr.area())) else {
                return (self.tell)(Event::Cancelled);
            };
            let area = Area { x: inside.x + open.at.0, y: inside.y + open.at.1, ..inside };
            let Some(at) = window else {
                return self.tell_taken(bgr, inside, windows::shown_in(&open.windows, area), Some(area));
            };
            let named = open.windows[at].named();
            match windows::uncovered(&open.windows, at, bgr, open.at) {
                Some(own) => {
                    let whole = to_picture(open.windows[at].area);
                    let inside = Area { x: inside.x - whole.x, y: inside.y - whole.y, ..inside };
                    self.tell_taken(&own, inside, named, Some(area));
                }
                None => self.tell_taken(bgr, inside, named, Some(area)),
            }
        });
        open.overlay.close();
    }
}

fn with_work(act: impl FnOnce(&mut Work)) {
    WORK.with(|work| {
        // A message can come while another is dealt with; that one is nothing this waits for.
        if let Ok(mut work) = work.try_borrow_mut()
            && let Some(work) = &mut *work
        {
            act(work);
        }
    });
}

fn hear(message: &MSG, asks: &Receiver<Ask>) {
    match message.message {
        WM_HOTKEY if message.hwnd.is_null() => {
            if let Some(kind) = Kind::pressed(message.wParam) {
                with_work(|work| work.ask(kind, false));
            }
        }
        WM_TIMER if message.hwnd.is_null() => with_work(|work| {
            if work.waiting.is_some_and(|(_, timer)| timer == message.wParam)
                && let Some(kind) = work.forget_wait()
            {
                work.take(kind, false);
            }
        }),
        WM_APP if message.hwnd.is_null() => {
            for ask in asks.try_iter() {
                with_work(|work| match ask {
                    Ask::Config(config) => work.use_config(*config),
                    Ask::Take(kind, without_us) => work.ask(kind, without_us),
                    Ask::Listen(on) => work.listen(on),
                });
            }
        }
        // SAFETY: a message of this thread's queue.
        _ => unsafe {
            TranslateMessage(message);
            DispatchMessageW(message);
        },
    }
    // What the selection's window heard is dealt with once it has returned.
    if let Some(end) = overlay::ended() {
        with_work(|work| work.close(end));
    }
}

/// Hears every message that waits, until the selection has something to show, and shows it. Only the newest place of the
/// mouse is drawn that way, however many came. Says whether the thread goes on.
fn step(mut hear: impl FnMut(&MSG)) -> bool {
    let mut message = MSG::default();
    // SAFETY: a local that outlives each call.
    while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
        if message.message == WM_QUIT {
            return false;
        }
        hear(&message);
        if overlay::due().is_some_and(|left| left.is_zero()) {
            break;
        }
    }
    overlay::frame();
    true
}

fn run(work: Work, asks: &Receiver<Ask>) {
    WORK.set(Some(work));
    let pace = Pace::new();
    while step(|message| hear(message, asks)) {
        with_work(|work| pace::hurry(work.open.is_some() || overlay::is_leaving()));
        pace.wait(overlay::due());
    }
}

// ── Public API ────────────────────────────
impl Captures {
    /// Starts the thread. `tell` hears on it what happens; `pretend` is a picture to take in place of the screen.
    pub fn start(
        config: Config,
        pretend: Option<PathBuf>,
        tell: impl Fn(Event) + Send + 'static,
    ) -> Result<Captures, String> {
        let ((asks, asked), (ready, started)) = (channel(), channel());
        let now = Mutex::new(config.clone());
        let thread = std::thread::Builder::new().name("captures".into());
        let begin = move || {
            #[cfg(test)]
            tests::hide();
            // Nothing is typed into the selection. Windows would get text input ready each time it has the keyboard, which can
            // hold it up for two seconds.
            // SAFETY: before this thread has a window, as it asks for. Looking for a message gives the thread a queue, so
            // what's posted to it from now on arrives.
            let thread = unsafe {
                ImmDisableIME(0);
                PeekMessageW(&mut MSG::default(), null_mut(), 0, 0, PM_NOREMOVE);
                GetCurrentThreadId()
            };
            let _ = ready.send(thread);
            let ink = ink_for(config.theme);
            let tell = Box::new(tell);
            let work = Work { tell, config, ink, pretend, waiting: None, listener: None, open: None };
            work.use_hotkeys();
            run(work, &asked);
        };
        thread.spawn(begin).map_err(|error| error.to_string())?;
        let thread = started.recv().map_err(|error| error.to_string())?;
        Ok(Captures(Some(Arc::new(Live { asks: Mutex::new(asks), thread, config: now }))))
    }

    fn ask(&self, ask: Ask) {
        let Some(live) = &self.0 else { return };
        let sent = live.asks.lock().unwrap_or_else(PoisonError::into_inner).send(ask);
        if sent.is_ok() {
            // SAFETY: a thread that ended only answers no.
            unsafe { PostThreadMessageW(live.thread, WM_APP, 0, 0) };
        }
    }

    /// Goes by `config` from now on.
    pub fn follow(&self, config: Config) {
        let Some(live) = &self.0 else { return };
        let mut now = live.config.lock().unwrap_or_else(PoisonError::into_inner);
        if *now != config {
            *now = config.clone();
            self.ask(Ask::Config(Box::new(config)));
        }
    }

    pub fn take(&self, kind: Kind) {
        self.ask(Ask::Take(kind, false));
    }

    /// The same without Broshot's own window on it, which may stay where it is.
    pub fn take_without_us(&self, kind: Kind) {
        self.ask(Ask::Take(kind, true));
    }

    /// Hears the next key as a hotkey, or stops hearing. The hotkeys rest meanwhile.
    pub fn listen(&self, on: bool) {
        self.ask(Ask::Listen(on));
    }
}

#[cfg(test)]
mod measure;
#[cfg(test)]
mod tests;
