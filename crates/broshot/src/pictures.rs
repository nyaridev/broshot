//! Pictures: the small pictures of the window. A page asks for one as it draws it; the last asked for loads first, so
//! what's on screen comes before what was scrolled past. The ones used last are kept.

// ── Imports ───────────────────────────────
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use broshot_core::Picture as Shot;
use broshot_core::catalog::Entry;
use iro_ui::rune::{El, Pixels, Tx};
use iro_ui::{Glyph, Image, ImageFit, Within, icons};

use crate::app::{App, Jobs};
use crate::capture::pace;
use crate::wake::Wake;

// ── Constants ─────────────────────────────
/// The size they're kept at, in pixels: twice a tile's points.
const SIZE: (u32, u32) = (480, 300);
/// About a tile, in points: a picture inside it shows at its own size.
const TILE: (u32, u32) = (SIZE.0 / 2, SIZE.1 / 2);
/// How many load at once.
const AT_ONCE: usize = 8;
/// How many wait: those before were scrolled past, and are asked for again when they come back.
const WAITING: usize = 100;
/// How many are kept, up to half a megabyte each, and how many go at once when it's more.
const KEPT: usize = 200;
const DROPPED: usize = 40;
/// Pictures that arrive this close together, in seconds, show together, so a full page draws a few times, not thirty.
const TOGETHER: f64 = 0.03;

// ── Types ─────────────────────────────────
/// A file as it was when it changed last: an edited one has another picture.
type Source = (PathBuf, i64);

/// A picture as it is now.
#[derive(Clone)]
enum Picture {
    Loading,
    /// It can't be shown.
    None,
    Ready(Pixels),
}

struct Slot {
    picture: Picture,
    /// When it was asked for last, counted in askings.
    used: u64,
}

pub struct Pictures {
    jobs: Jobs,
    slots: RefCell<HashMap<Source, Slot>>,
    waiting: RefCell<Vec<Source>>,
    loading: Cell<usize>,
    asked: Cell<u64>,
    /// When the first that isn't shown yet arrived.
    arrived: Option<f64>,
}

// ── Private helpers ───────────────────────
/// The picture as it's kept: made smaller when it's larger than a tile, and never larger, so a tiny one has empty room
/// around it.
fn small(picture: &Shot) -> Shot {
    let (width, height) = (picture.width, picture.height);
    if width >= TILE.0 || height >= TILE.1 {
        return picture.fitted(SIZE.0, SIZE.1);
    }
    let mut room = Shot::filled(TILE.0, TILE.1, [0; 4]);
    let (left, top) = ((TILE.0 - width) / 2, (TILE.1 - height) / 2);
    for (y, line) in picture.rows(picture.area()).enumerate() {
        let at = ((top as usize + y) * TILE.0 as usize + left as usize) * 4;
        room.rgba[at..at + line.len()].copy_from_slice(line);
    }
    room
}

// ── Public API ────────────────────────────
impl Pictures {
    pub fn new(jobs: Jobs) -> Pictures {
        Pictures {
            jobs,
            slots: RefCell::default(),
            waiting: RefCell::default(),
            loading: Cell::default(),
            asked: Cell::default(),
            arrived: None,
        }
    }

    /// The picture as far as it is, starting to load it when it's new.
    fn get(&self, source: Source) -> Picture {
        let used = self.asked.replace(self.asked.get() + 1);
        let mut slots = self.slots.borrow_mut();
        if let Some(slot) = slots.get_mut(&source) {
            slot.used = used;
            return slot.picture.clone();
        }
        slots.insert(source.clone(), Slot { picture: Picture::Loading, used });
        let mut waiting = self.waiting.borrow_mut();
        waiting.push(source);
        if waiting.len() > WAITING {
            slots.remove(&waiting.remove(0));
        }
        drop((waiting, slots));
        self.load();
        Picture::Loading
    }

    /// Gives a file its picture, for scenes.
    #[cfg(any(test, debug_assertions))]
    pub fn pretend(&self, path: PathBuf, modified: i64, picture: &Shot) {
        let small = small(picture);
        let ready = Picture::Ready(Pixels::from_rgba(small.width, small.height, small.rgba));
        self.slots.borrow_mut().insert((path, modified), Slot { picture: ready, used: 0 });
    }

    /// Starts as many as may load at once.
    fn load(&self) {
        while self.loading.get() < AT_ONCE && self.jobs.window().is_some() {
            let Some(source) = self.waiting.borrow_mut().pop() else { return };
            self.loading.set(self.loading.get() + 1);
            let path = source.0.clone();
            let work = move |_| pace::last(|| Shot::read(&path).map(|picture| small(&picture)));
            self.jobs.run("picture", work, move |s, picture, tx| s.pictures.land(&source, picture, tx));
        }
    }

    fn land(&mut self, source: &Source, picture: Result<Shot, String>, tx: &mut Tx) {
        self.loading.set(self.loading.get() - 1);
        self.load();
        let slots = self.slots.get_mut();
        if let Some(slot) = slots.get_mut(source) {
            let ready = |small: Shot| Picture::Ready(Pixels::from_rgba(small.width, small.height, small.rgba));
            slot.picture = picture.map_or(Picture::None, ready);
            self.arrived.get_or_insert(tx.clock());
        }
        if slots.len() > KEPT {
            let mut used: Vec<u64> = slots.values().map(|slot| slot.used).collect();
            used.sort_unstable();
            let oldest = used[DROPPED];
            slots.retain(|_, slot| slot.used >= oldest || matches!(slot.picture, Picture::Loading));
        }
        tx.live_only();
    }

    /// The small picture of a screenshot, all of it, in a box of 16 by 10: a pulse while it loads, an icon when it can't be shown.
    pub fn small(&self, entry: &Entry, within: &impl Within) -> El {
        let image = Image::new("").ratio(1.6).fit(ImageFit::Contain);
        match self.get((entry.path.clone(), entry.modified)) {
            Picture::Loading => image,
            Picture::None => image.failed(true).fallback(|c| Glyph::new(&icons::IMAGE_OFF).size(28.0).build(c)),
            Picture::Ready(pixels) => image.src(&pixels),
        }
        .build(within)
        .a11y_hidden()
    }
}

/// Shows what arrived; says whether something did.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let Some(arrived) = s.pictures.arrived else { return false };
    let left = arrived + TOGETHER - now;
    if left > 0.0 {
        Wake::Pictures.after(tx, left);
        return false;
    }
    s.pictures.arrived = None;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_made_smaller_but_never_larger() {
        let size = |width, height| {
            let small = small(&Shot::filled(width, height, [9, 9, 9, 255]));
            (small.width, small.height)
        };
        assert_eq!((size(1920, 1080), size(300, 1200)), ((480, 270), (75, 300)));
        assert_eq!(size(400, 40), (400, 40));
        let tiny = small(&Shot::filled(40, 10, [9, 9, 9, 255]));
        assert_eq!((tiny.width, tiny.height), TILE);
        assert_eq!((tiny.pixel(100, 70), tiny.pixel(139, 79)), ([9, 9, 9, 255], [9, 9, 9, 255]));
        assert_eq!((tiny.pixel(99, 70)[3], tiny.pixel(140, 79)[3], tiny.pixel(120, 80)[3]), (0, 0, 0));
    }
}
