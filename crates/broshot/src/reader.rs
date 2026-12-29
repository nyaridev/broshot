//! Reader: has Mirage read screenshots, one after the other on a thread of its own. The engine is another program
//! (docs/adr/0003-reading-with-mirage.md), so nothing it does can stop the app, and it's let go of when nothing was asked
//! for a while.

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use broshot_core::catalog::Catalog;
use broshot_core::mirage::helper::Helper;
use broshot_core::mirage::{self, Go, Reading};
use broshot_core::settings::Settings;
use broshot_core::tags::Rule;
use broshot_core::{library as shelf, tags};
use iro_ui::rune::AppHandle;

use crate::app::{App, to_its_end};
use crate::capture::pace;
use crate::shots::{self, Shot};
use crate::{config, library, viewer};

// ── Constants ─────────────────────────────
/// How long the engine stays ready after its last screenshot. It takes 105 MB, and 20 ms to come back.
const REST: Duration = Duration::from_secs(60);
/// The second engine is for when somebody waits, on a PC with this many threads: each takes four
/// (docs/adr/0003-reading-with-mirage.md).
const ENOUGH: usize = 8;

// ── Types ─────────────────────────────────
/// What the reader goes by.
#[derive(Clone, Debug, Default, PartialEq)]
struct Rules {
    on: bool,
    rules: Vec<Rule>,
}

enum Ask {
    /// The settings changed.
    Rules(Rules),
    /// A screenshot waits in the catalog.
    Look,
    /// Someone waits for this one's text.
    Now(Box<Now>),
}

struct Now {
    shot: Shot,
    /// Its file, when it has one: then the reading is kept.
    path: Option<PathBuf>,
    with_picture: bool,
}

/// A screenshot by its id, and what's known of it.
type Known = (i64, Arc<Reading>);

/// What the window and the thread both know.
#[derive(Clone, Default)]
struct Between {
    /// Something was asked that doesn't wait, so the thread looks up between two pieces of a picture.
    asked: Arc<AtomicBool>,
    /// The screenshot that's open, which is read before the others that wait.
    open: Arc<Mutex<Option<i64>>>,
    /// The one that's being read, and what's known of it so far.
    so_far: Arc<Mutex<Option<Known>>>,
}

/// The way to the reading thread. A window on made-up data has none.
#[derive(Default)]
pub struct Reader(Option<Live>);

struct Live {
    asks: Mutex<Sender<Ask>>,
    between: Between,
    rules: Rules,
}

struct Work {
    window: AppHandle<App>,
    dir: PathBuf,
    helpers: Vec<Helper>,
    between: Between,
    now: Rules,
}

// ── The thread ────────────────────────────
fn held<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Work {
    fn read_now(&mut self, now: Now) {
        let go_on = || {
            pace::stand_back();
            Go::Hurry
        };
        let reading = to_its_end(|| {
            let reading = mirage::read(&now.shot.picture, &mut self.helpers, go_on, |_| {})?;
            let reading = reading.ok_or("Mirage stopped before the end.")?;
            // So it isn't read twice. A reading that can't be kept is still the one that was asked for.
            if let Some(path) = &now.path
                && let Err(why) = self.keep(path, &reading)
            {
                eprintln!("broshot: a reading wasn't kept: {why}");
            }
            Ok(reading)
        });
        let Now { shot, path, with_picture } = now;
        self.window.update(move |s, _| {
            library::changed(s);
            shots::was_read(s, shot, reading, with_picture, path.is_none() && !with_picture);
        });
    }

    fn keep(&self, path: &std::path::Path, reading: &Reading) -> Result<(), String> {
        let mut catalog = Catalog::open(&self.dir)?;
        let Some(entry) = catalog.entry(path)? else { return Ok(()) };
        catalog.keep_reading(&entry, reading)?;
        catalog.set_automatic(entry.id, &tags::automatic(&entry.app, &entry.title, Some(reading), &self.now.rules))
    }

    /// Reads what waits in the catalog until nothing does, or something else is asked.
    fn read_waiting(&mut self) {
        let Between { asked, open, so_far } = self.between.clone();
        let window = self.window.clone();
        // What's open shows it as it's read. One that's opened later finds it kept here.
        let tell = |id: i64, reading: &Reading| {
            let reading = Arc::new(reading.clone());
            *held(&so_far) = Some((id, reading.clone()));
            if *held(&open) == Some(id) {
                window.update(move |s, tx| viewer::reads(s, id, reading, tx));
            }
        };
        let read = to_its_end(|| {
            let mut catalog = Catalog::open(&self.dir)?;
            while !asked.load(Ordering::SeqCst) {
                let go_on = |id| {
                    pace::stand_back();
                    match *held(&open) {
                        _ if asked.load(Ordering::SeqCst) => Go::Stop,
                        Some(open) if open == id => Go::Hurry,
                        _ => Go::Calmly,
                    }
                };
                let first = *held(&open);
                let read = shelf::read_next(&mut catalog, &mut self.helpers, &self.now.rules, first, go_on, tell);
                *held(&so_far) = None;
                let Some(id) = read? else { break };
                self.window.update(move |s, _| library::was_read(s, id));
            }
            Ok(())
        });
        if let Err(why) = read {
            eprintln!("broshot: reading stopped: {why}");
        }
    }

    fn tag_again(&self) {
        let tagged = Catalog::open(&self.dir).and_then(|mut catalog| shelf::tag_again(&mut catalog, &self.now.rules));
        if let Err(why) = tagged {
            eprintln!("broshot: the tags are as they were: {why}");
        }
        self.window.update(|s, _| library::changed(s));
    }

    fn run(mut self, asks: &Receiver<Ask>) {
        loop {
            let ask = if self.helpers.iter().any(Helper::is_running) {
                match asks.recv_timeout(REST) {
                    Err(RecvTimeoutError::Timeout) => {
                        self.helpers.iter_mut().for_each(Helper::rest);
                        continue;
                    }
                    ask => ask.ok(),
                }
            } else {
                asks.recv().ok()
            };
            let Some(first) = ask else { return };
            // Before the rest is taken: an ask that comes now is seen in the next round.
            self.between.asked.store(false, Ordering::SeqCst);
            for ask in std::iter::once(first).chain(asks.try_iter()) {
                match ask {
                    Ask::Rules(rules) => {
                        let changed = rules.rules != self.now.rules;
                        self.now = rules;
                        if changed {
                            self.tag_again();
                        }
                        if !self.now.on {
                            self.helpers.iter_mut().for_each(Helper::rest);
                        }
                    }
                    Ask::Look => {}
                    Ask::Now(now) => self.read_now(*now),
                }
            }
            if self.now.on {
                self.read_waiting();
            }
        }
    }
}

// ── Public API ────────────────────────────
impl Reader {
    /// Starts the thread, and reads what still waits from the last run.
    pub fn start(window: AppHandle<App>, dir: PathBuf, settings: &Settings) -> Reader {
        let (asks, asked_for) = channel();
        let (program, engine) = config::mirage();
        let count = if thread::available_parallelism().is_ok_and(|threads| threads.get() >= ENOUGH) { 2 } else { 1 };
        let one = |_| Helper::new(program.clone(), vec![engine.to_string_lossy().into_owned()]);
        let helpers = (0..count).map(one).collect();
        let between = Between::default();
        let rules = Rules { on: settings.mirage.on, rules: settings.mirage.rules.clone() };
        let work = Work { window, dir, helpers, between: between.clone(), now: rules.clone() };
        let thread = thread::Builder::new().name("mirage".into()).spawn(move || work.run(&asked_for));
        if let Err(error) = thread {
            eprintln!("broshot: can't start reading: {error}");
            return Reader(None);
        }
        let reader = Reader(Some(Live { asks: Mutex::new(asks), between, rules }));
        reader.look();
        reader
    }

    fn ask(&self, ask: Ask) {
        let Some(live) = &self.0 else { return };
        // What only waits has its turn after the one that's being read, which would begin anew.
        if !matches!(ask, Ask::Look) {
            live.between.asked.store(true, Ordering::SeqCst);
        }
        // A thread that ended reads nothing more; the catalog still knows what waits.
        let _ = held(&live.asks).send(ask);
    }

    /// Reads what waits in the catalog.
    pub fn look(&self) {
        self.ask(Ask::Look);
    }

    /// The screenshot `id` is open now, or none. If it `waits`, it's read before the others. Gives what's known of it when
    /// it's being read already.
    pub fn open(&self, id: Option<i64>, waits: bool) -> Option<Arc<Reading>> {
        let live = self.0.as_ref()?;
        *held(&live.between.open) = id;
        let now = held(&live.between.so_far).clone();
        match now {
            Some((read, so_far)) if Some(read) == id => return Some(so_far),
            Some(_) if waits => live.between.asked.store(true, Ordering::SeqCst),
            _ => {}
        }
        if waits {
            self.look();
        }
        None
    }

    /// Reads this one before the others, for its text.
    pub fn read_now(&self, shot: Shot, path: Option<PathBuf>, with_picture: bool) {
        self.ask(Ask::Now(Box::new(Now { shot, path, with_picture })));
    }

    /// Goes by the settings from now on.
    pub fn follow(&mut self, settings: &Settings) {
        let mirage = &settings.mirage;
        let Some(live) = &mut self.0 else { return };
        if live.rules.on == mirage.on && live.rules.rules == mirage.rules {
            return;
        }
        live.rules = Rules { on: mirage.on, rules: mirage.rules.clone() };
        let rules = live.rules.clone();
        self.ask(Ask::Rules(rules));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_screenshot_goes_first_and_nothing_else_stops_a_reading() {
        let (asks, asked_for) = channel();
        let between = Between::default();
        let rules = Rules::default();
        let reader = Reader(Some(Live { asks: Mutex::new(asks), between: between.clone(), rules }));
        let stops = || between.asked.swap(false, Ordering::SeqCst);
        let looks = || asked_for.try_iter().filter(|ask| matches!(ask, Ask::Look)).count();

        // Another screenshot was taken while one is read: that one goes on, and the new one is next.
        let so_far = Arc::new(Reading { description: "A cat".into(), ..Reading::default() });
        *held(&between.so_far) = Some((7, so_far.clone()));
        reader.look();
        assert_eq!((stops(), looks()), (false, 1));
        // The one that's read is opened: it shows what's known, and goes on too.
        assert_eq!(reader.open(Some(7), true), Some(so_far));
        assert_eq!((stops(), looks(), *held(&between.open)), (false, 0, Some(7)));
        // Another that waits is opened: it takes the turn.
        assert_eq!(reader.open(Some(8), true), None);
        assert_eq!((stops(), looks(), *held(&between.open)), (true, 1, Some(8)));
        // One that's read long ago is opened, then none.
        assert_eq!((reader.open(Some(3), false), reader.open(None, false)), (None, None));
        assert_eq!((stops(), looks(), *held(&between.open)), (false, 0, None));
    }
}
