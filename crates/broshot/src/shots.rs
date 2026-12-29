//! Shots: what happens to a screenshot once it's taken: a preset is asked for, it's saved, copied and opened in the editor,
//! as the settings say. The picture is only let go of once it's in a file: one that can't be saved anywhere stays, and the
//! window says so until it's saved.

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use broshot_core::catalog::Catalog;
use broshot_core::mirage::Reading;
use broshot_core::picture::Format;
use broshot_core::save::Saved;
use broshot_core::settings::{After, Preset};
use broshot_core::{Picture, library as shelf, names, save};
use iro_ui::rune::{OverlayHandle, Tx};

use crate::app::{self, App};
use crate::capture::{Event, Kind, Taken};
use crate::clipboard;
use crate::pictures::{self, Source};
use crate::system::card::{self, Card, Says};
use crate::system::chooser::{self, Chooser};
use crate::{config, editor, folders, hotkeys, library};

// ── Constants ─────────────────────────────
/// Nothing but what's added to it.
const NOTHING: After = After { save: false, copy: false, copy_text: false, edit: false, choose: false };
/// How long the app's end waits for screenshots on their way to the disk.
const PATIENCE: Duration = Duration::from_secs(10);

// ── State ─────────────────────────────────
/// Screenshots on their way to the disk, for the app's end, which can't wait for a job's answer.
static ON_THE_WAY: AtomicUsize = AtomicUsize::new(0);

/// A screenshot with what's known of it.
#[derive(Clone)]
pub struct Shot {
    pub picture: Arc<Picture>,
    pub about: names::Shot,
}

#[derive(Default)]
pub struct State {
    /// How many are on their way to the disk.
    saving: usize,
    /// Those that wait for a preset to be picked.
    choosing: Vec<Shot>,
    /// Those that couldn't be saved anywhere, and why the last one couldn't.
    pub lost: Vec<Shot>,
    pub why: String,
    /// A capture was asked for in the window, which is in front again after it.
    away: bool,
    /// The small windows over the screen; none on made-up data.
    pub card: Option<OverlayHandle<Card>>,
    pub chooser: Option<OverlayHandle<Chooser>>,
}

/// What came of a screenshot in the background.
struct Kept {
    /// None when it isn't to be saved.
    saved: Option<Result<Saved, String>>,
    copied: Option<Result<(), String>>,
    /// Its small picture for the library, made from the one at hand: nobody waits for the file to be read again.
    small: Option<(Source, Picture)>,
}

/// Counts a screenshot as on its way for as long as it's there, also when saving it crashes.
pub struct OnTheWay;

impl OnTheWay {
    pub fn new() -> OnTheWay {
        ON_THE_WAY.fetch_add(1, Ordering::SeqCst);
        OnTheWay
    }
}

impl Drop for OnTheWay {
    fn drop(&mut self) {
        ON_THE_WAY.fetch_sub(1, Ordering::SeqCst);
    }
}

// ── Private helpers ───────────────────────
fn come_back(s: &mut App) {
    if std::mem::take(&mut s.shots.away) {
        app::open(s);
    }
}

/// Saves a screenshot by `preset`, copies it, or both.
fn keep(s: &mut App, shot: Shot, preset: Option<Preset>, after: After) {
    s.shots.saving += 1;
    if after.save || after.copy {
        // At once, as it says that the screenshot is taken. What came of it follows on the same card.
        let says = Says::new(if after.save { "Saving…" } else { "Copying…" }, String::new());
        card::show(s, says.of(&shot.picture, None));
    }
    let (own, way) = (shot.clone(), OnTheWay::new());
    let (reads, rules) = (s.settings.mirage.on, s.settings.mirage.rules.clone());
    let work = move |dir: PathBuf| {
        let _way = way;
        // The clipboard and most files take a PNG. It's made once, by whichever needs it first, as that's what takes longest
        // of a picture full of text. Neither waits for the other: another program may hold the clipboard for a while.
        let png = OnceLock::new();
        let packed = || png.get_or_init(|| own.picture.encode(Format::Png, 100)).as_ref();
        let (saved, copied) = std::thread::scope(|threads| {
            let copy = || clipboard::copy_packed(Some(&own.picture), || packed().ok(), None);
            let copying = after.copy.then(|| threads.spawn(copy));
            let saved = preset.map(|preset| {
                folders::make_usual(&preset.folder);
                let safe = config::safe(&dir);
                if preset.format == Format::Png {
                    packed().map_err(Clone::clone).and_then(|png| save::save_bytes(png, &preset, &own.about, &safe))
                } else {
                    save::save(&own.picture, &preset, &own.about, &safe)
                }
            });
            // A crash there is a copy that failed, and the file is safe.
            let copied = copying.map(|copying| copying.join().unwrap_or_else(|_| Err("Copying it crashed.".into())));
            (saved, copied)
        });
        let mut small = None;
        if let Some(Ok(saved)) = &saved {
            let add = |mut catalog| shelf::add(&mut catalog, &saved.path, &own.about, reads, &rules);
            match Catalog::open(&dir).and_then(add) {
                Ok(entry) => small = Some(((entry.path, entry.modified), pictures::small(&own.picture))),
                // The screenshot is safe; a look at the folder finds it later.
                Err(why) => eprintln!("broshot: the library doesn't know {} yet: {why}", saved.path.display()),
            }
        }
        Ok(Kept { saved, copied, small })
    };
    s.jobs.run("save screenshot", work, move |s, kept, tx| {
        s.shots.saving -= 1;
        // A crash is a screenshot that wasn't saved, like any other.
        let kept = kept.unwrap_or_else(|why| Kept { saved: Some(Err(why)), copied: None, small: None });
        settle(s, shot, kept, after, tx);
    });
}

/// Says what came of a screenshot, and goes on with it.
fn settle(s: &mut App, shot: Shot, kept: Kept, after: After, tx: &mut Tx) {
    // It was only to be copied or saved, and that failed: it's nowhere else.
    let failed = match (&kept.saved, &kept.copied) {
        (Some(Err(why)), _) => Some(why.clone()),
        (None, Some(Err(why))) if !after.edit => Some(why.clone()),
        _ => None,
    };
    if let Some(why) = failed {
        card::show(s, Says::warning("The screenshot wasn't saved", why.clone()).of(&shot.picture, None));
        s.shots.lost.push(shot);
        s.shots.why = why;
        s.shots.away = false;
        // Nobody may miss this one.
        return app::open(s);
    }
    if let Some((source, small)) = kept.small {
        s.pictures.put(source, small);
    }
    let path = match kept.saved {
        Some(Ok(saved)) => {
            library::changed(s);
            s.reader.look();
            let file = saved.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let folder =
                saved.path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned();
            let says = match saved.moved {
                Some(why) => Says::warning("Saved in the safe folder", why),
                None => Says::new(if after.copy { "Saved and copied" } else { "Saved" }, format!("{file} in {folder}")),
            };
            card::show(s, says.of(&shot.picture, Some(saved.path.clone())));
            Some(saved.path)
        }
        Some(Err(_)) | None => {
            if after.copy || after.copy_text {
                let says = if after.copy { "Copied" } else { "Reading the text" };
                card::show(s, Says::new(says, String::new()).of(&shot.picture, None));
            }
            None
        }
    };
    if let Some(Err(why)) = kept.copied {
        card::show(s, Says::warning("The screenshot wasn't copied", why).of(&shot.picture, path.clone()));
    }
    if after.copy_text {
        s.reader.read_now(shot.clone(), path.clone(), after.copy);
    }
    if after.edit {
        s.shots.away = false;
        let only_there = path.is_none();
        if !editor::open(s, shot.clone(), path) && only_there {
            // The editor holds another one with marks that aren't saved, so this one goes to a file instead.
            let preset = s.settings.picked().clone();
            keep(s, shot, Some(preset), After { save: true, ..NOTHING });
        }
        app::open(s);
    }
    come_back(s);
    tx.live_only();
}

fn taken(s: &mut App, taken: Taken, tx: &mut Tx) {
    if taken.selected.is_some() {
        s.settings.capture.last = taken.selected;
    }
    let shot = Shot { picture: Arc::new(taken.picture), about: taken.shot };
    let mut after = s.settings.capture.after;
    after.copy_text &= s.settings.mirage.on;
    // With everything off it would be gone.
    after.copy |= !after.save && !after.edit && !after.copy_text;
    if after.save && after.choose && s.settings.presets.len() > 1 {
        s.shots.choosing.push(shot);
        return chooser::show(s);
    }
    let preset = after.save.then(|| s.settings.picked().clone());
    keep(s, shot, preset, after);
    tx.live_only();
}

// ── Public API ────────────────────────────
/// The capture thread has something to say.
pub fn heard(s: &mut App, event: Event, tx: &mut Tx) {
    match event {
        Event::Taken(one) => taken(s, *one, tx),
        Event::Cancelled => come_back(s),
        Event::Failed(why) => {
            card::show(s, Says::warning("No screenshot was taken", why));
            come_back(s);
        }
        // What Windows and the listener say is no click, and Rune would show it at once.
        Event::Hotkeys(standing) => {
            tx.animated();
            s.standing = Some(standing);
        }
        Event::Heard(keys) => {
            tx.animated();
            hotkeys::heard(s, keys);
        }
    }
}

/// A preset was picked for the screenshots that wait for one. Without one the usual preset saves them: only `Drop` lets
/// them go.
pub fn chosen(s: &mut App, picked: chooser::Picked) {
    let after = s.settings.capture.after;
    for shot in std::mem::take(&mut s.shots.choosing) {
        let preset = match picked {
            chooser::Picked::Preset(id) => {
                let picked = s.settings.presets.iter().find(|preset| preset.id == id);
                picked.cloned()
            }
            chooser::Picked::Usual => None,
            chooser::Picked::Drop => continue,
        };
        let preset = preset.unwrap_or_else(|| s.settings.picked().clone());
        keep(s, shot, Some(preset), after);
    }
    if picked == chooser::Picked::Drop {
        come_back(s);
    }
}

/// Takes a screenshot from a button in the window, which is on none.
pub fn take_from_window(s: &mut App, kind: Kind, tx: &mut Tx) {
    if s.jobs.window().is_none() || std::mem::replace(&mut s.shots.away, true) {
        return;
    }
    if s.settings.capture.delay == 0 {
        return s.captures.take_without_us(kind);
    }
    // The wait is for something in another app, which the window would be over.
    tx.minimize();
    s.captures.take(kind);
}

/// Mirage read a screenshot whose text was to be copied. One that's nowhere else is copied itself when it has none.
pub fn was_read(s: &mut App, shot: Shot, reading: Result<Reading, String>, with_picture: bool, nowhere_else: bool) {
    let (text, says) = match reading {
        Err(why) => (String::new(), Says::warning("The text wasn't read", why)),
        Ok(reading) => (reading.text(), Says::new("No text found", String::new())),
    };
    if text.is_empty() {
        card::show(s, says.of(&shot.picture, None));
        if nowhere_else {
            keep(s, shot, None, After { copy: true, ..NOTHING });
        }
        return;
    }
    let first = text.lines().next().unwrap_or_default().to_string();
    let picture = shot.picture.clone();
    // Together with the picture when that was copied too: each program takes the one it can use.
    let work = move |_| clipboard::copy(with_picture.then_some(&*shot.picture), Some(&text));
    s.jobs.run("copy text", work, move |s, copied, _| {
        let says = match copied {
            Ok(()) => Says::new("Text copied", first),
            Err(why) => Says::warning("The text wasn't copied", why),
        };
        card::show(s, says.of(&picture, None));
    });
}

/// Saves an edited screenshot that has no file yet, as the settings say for a new one.
pub fn save_edited(s: &mut App, shot: Shot, tx: &mut Tx) {
    let after = After { save: true, copy: s.settings.capture.after.copy, ..NOTHING };
    let preset = s.settings.picked().clone();
    keep(s, shot, Some(preset), after);
    tx.live_only();
}

/// Tries again to save what couldn't be, in `folder` when one was picked.
pub fn save_lost(s: &mut App, folder: Option<PathBuf>) {
    let mut preset = s.settings.picked().clone();
    if let Some(folder) = folder {
        preset.folder = folder;
    }
    for shot in std::mem::take(&mut s.shots.lost) {
        keep(s, shot, Some(preset.clone()), After { save: true, ..NOTHING });
    }
}

/// The app is about to end: the usual preset saves what still waits for one to be picked.
pub fn decide(s: &mut App) {
    if !s.shots.choosing.is_empty() {
        chosen(s, chooser::Picked::Usual);
    }
}

impl State {
    /// Screenshots are on their way to the disk, or wait for a preset.
    pub fn busy(&self) -> bool {
        self.saving > 0 || !self.choosing.is_empty()
    }
}

/// Waits until every screenshot is on the disk, or for as long as Windows may wait for the app.
pub fn wait_for_saves() {
    let start = Instant::now();
    while ON_THE_WAY.load(Ordering::SeqCst) > 0 && start.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Tool;
    use crate::fake;

    fn shot() -> Shot {
        Shot { picture: Arc::new(fake::screenshot(1)), about: names::Shot::default() }
    }

    #[test]
    fn a_screenshot_that_waits_for_a_preset_is_saved_when_the_app_ends() {
        let mut s = fake::app();
        s.shots.choosing.push(shot());
        assert!(crate::shell::leaving::unsaved(&s), "an update waits for it");
        assert!(crate::shell::leaving::holds(&mut s), "so does the end");
        assert_eq!((s.shots.choosing.len(), s.shots.saving), (0, 1), "the usual preset has it");
    }

    #[test]
    fn a_picture_that_is_nowhere_else_is_kept() {
        let (refused, only_edit) =
            (|| Some(Err("Another program is using the clipboard.".to_string())), After { edit: true, ..NOTHING });
        let mut rt = fake::window(fake::app());
        rt.update(|s, tx| {
            settle(s, shot(), Kept { saved: None, copied: refused(), small: None }, After { copy: true, ..NOTHING }, tx)
        });
        assert_eq!(rt.state.shots.lost.len(), 1, "a copy that failed is all there was");
        // An editor with marks in it takes no other: that one goes to a file.
        let mut rt = fake::window(fake::editing(Tool::Arrow, None));
        rt.update(|s, tx| settle(s, shot(), Kept { saved: None, copied: None, small: None }, only_edit, tx));
        assert_eq!(rt.state.shots.saving, 1);
        // A text was asked for and there's none: the picture is copied.
        let mut rt = fake::window(fake::app());
        rt.update(|s, _| was_read(s, shot(), Ok(Reading::default()), false, true));
        assert_eq!(rt.state.shots.saving, 1);
    }
}
