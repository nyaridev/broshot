//! Reader: has Mirage read screenshots, one after the other on a thread of its own. The engine is another program
//! (docs/adr/0003-reading-with-mirage.md), so nothing it does can stop the app, and it's let go of when nothing was asked
//! for a while.

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use broshot_core::catalog::Catalog;
use broshot_core::mirage::helper::Helper;
use broshot_core::mirage::{self, Reading};
use broshot_core::settings::Settings;
use broshot_core::tags::Rule;
use broshot_core::{library as shelf, tags};
use iro_ui::rune::AppHandle;

use crate::app::{App, to_its_end};
use crate::capture::pace;
use crate::shots::{self, Shot};
use crate::{config, library};

// ── Constants ─────────────────────────────
/// How long the engine stays ready after its last screenshot. It takes 105 MB, and 20 ms to come back.
const REST: Duration = Duration::from_secs(60);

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

/// The way to the reading thread. A window on made-up data has none.
#[derive(Default)]
pub struct Reader(Option<Live>);

struct Live {
    asks: Mutex<Sender<Ask>>,
    /// Something was asked, so the thread looks up between two pieces of a picture.
    asked: Arc<AtomicBool>,
    rules: Rules,
}

struct Work {
    window: AppHandle<App>,
    dir: PathBuf,
    helper: Helper,
    asked: Arc<AtomicBool>,
    now: Rules,
}

// ── The thread ────────────────────────────
impl Work {
    fn read_now(&mut self, now: Now) {
        let go_on = || {
            pace::stand_back();
            true
        };
        let reading = to_its_end(|| {
            let reading = mirage::read(&now.shot.picture, &mut self.helper, go_on)?;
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
        let asked = self.asked.clone();
        let read = to_its_end(|| {
            let mut catalog = Catalog::open(&self.dir)?;
            while !asked.load(Ordering::SeqCst) {
                let go_on = || {
                    pace::stand_back();
                    !asked.load(Ordering::SeqCst)
                };
                let Some(id) = shelf::read_next(&mut catalog, &mut self.helper, &self.now.rules, go_on)? else { break };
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
            let ask = if self.helper.is_running() {
                match asks.recv_timeout(REST) {
                    Err(RecvTimeoutError::Timeout) => {
                        self.helper.rest();
                        continue;
                    }
                    ask => ask.ok(),
                }
            } else {
                asks.recv().ok()
            };
            let Some(first) = ask else { return };
            // Before the rest is taken: an ask that comes now is seen in the next round.
            self.asked.store(false, Ordering::SeqCst);
            for ask in std::iter::once(first).chain(asks.try_iter()) {
                match ask {
                    Ask::Rules(rules) => {
                        let changed = rules.rules != self.now.rules;
                        self.now = rules;
                        if changed {
                            self.tag_again();
                        }
                        if !self.now.on {
                            self.helper.rest();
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
        let helper = Helper::new(program, vec![engine.to_string_lossy().into_owned()]);
        let asked = Arc::new(AtomicBool::new(false));
        let rules = Rules { on: settings.mirage.on, rules: settings.mirage.rules.clone() };
        let work = Work { window, dir, helper, asked: asked.clone(), now: rules.clone() };
        let thread = std::thread::Builder::new().name("mirage".into()).spawn(move || work.run(&asked_for));
        if let Err(error) = thread {
            eprintln!("broshot: can't start reading: {error}");
            return Reader(None);
        }
        let reader = Reader(Some(Live { asks: Mutex::new(asks), asked, rules }));
        reader.look();
        reader
    }

    fn ask(&self, ask: Ask) {
        let Some(live) = &self.0 else { return };
        live.asked.store(true, Ordering::SeqCst);
        // A thread that ended reads nothing more; the catalog still knows what waits.
        let _ = live.asks.lock().unwrap_or_else(PoisonError::into_inner).send(ask);
    }

    /// Reads what waits in the catalog.
    pub fn look(&self) {
        self.ask(Ask::Look);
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
