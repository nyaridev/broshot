//! Fake: the window on made-up data, for pictures (`--scene`) and tests, which neither read nor write the disk; and a
//! folder of made-up screenshots to try the app with (`--sample`).

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use broshot_core::catalog::{self, Catalog, Entry};
use broshot_core::edit::Mark;
use broshot_core::library::{self, Library};
use broshot_core::mirage::{Line, Object, Reading};
use broshot_core::picture::Format;
use broshot_core::settings::{self, After, Preset, Settings, Theme};
use broshot_core::shapes::Shape;
use broshot_core::tags::Rule;
use broshot_core::{Area, Picture, names, save};
use chrono::{Local, TimeZone};
use iro_ui::rune::Tx;

use crate::app::{App, Jobs, Scene, View, fonts};
use crate::capture::{Kind, Standing};
use crate::editor::{self, Tool};
use crate::folders;
use crate::parts::menu;
use crate::settings_page::Section;
use crate::shell::curtain;
use crate::shots::Shot;
use crate::update::Step;
use crate::viewer;

// ── Constants ─────────────────────────────
const FOLDER: &str = "C:/path/to/Pictures/Broshot";
const SIZE: (u32, u32) = (1280, 800);
const INK: [u8; 4] = [36, 41, 51, 255];
const SOFT: [u8; 4] = [110, 118, 132, 255];
/// The app, the title, the description and the tags of each made-up screenshot.
const SHOTS: [(&str, &str, &str, &[&str]); 8] = [
    ("Firefox", "Invoice 2026/118", "An invoice on a white page.", &["firefox", "invoice"]),
    ("Visual Studio Code", "search.rs", "Source code in a dark editor.", &["code", "visual studio code"]),
    ("Photos", "beach.jpg", "A red boat on the sea at sunset.", &["boat", "photos", "sunset"]),
    ("Discord", "general", "A chat between three people.", &["chat", "discord"]),
    ("Firefox", "Rower miejski", "A page that sells a bicycle.", &["bicycle", "firefox"]),
    ("Terminal", "cargo test", "Text in a dark terminal.", &["terminal"]),
    ("Excel", "Budget", "A table with numbers.", &["excel", "table"]),
    ("Explorer", "Downloads", "A list of files.", &["explorer"]),
];

pub const SCENES: &[Scene] = &[
    ("capture", |s| *s = app()),
    ("capture-dark", |s| *s = dark(app())),
    ("capture-taken", |s| *s = with_taken_hotkey()),
    ("capture-taken-dark", |s| *s = dark(with_taken_hotkey())),
    ("capture-only-copied", |s| {
        *s = app();
        s.settings.capture.after = After { save: false, copy: false, copy_text: false, edit: false, choose: false };
        s.settings.mirage.on = false;
    }),
    ("capture-not-saved-dark", |s| {
        *s = dark(app());
        s.settings.capture.after.save = false;
    }),
    ("first-run", |s| *s = first_run()),
    ("first-run-dark", |s| *s = dark(first_run())),
    ("first-run-asking", |s| {
        *s = first_run();
        folders::pretend(s, "C:/path/to/Pictures", true);
    }),
    ("folder-asking", |s| {
        *s = dark(settings_at(Section::Saving));
        folders::pretend(s, "D:/Screenshots", false);
    }),
    ("library", |s| *s = library()),
    ("library-dark", |s| *s = dark(library())),
    ("library-reading", |s| {
        *s = library();
        s.library.pretend(shelf(SHOTS.len()), (3, 0));
    }),
    ("library-search", |s| {
        *s = library();
        s.library.pretend_search("faktura");
    }),
    ("library-close", |s| {
        *s = dark(library());
        s.library.pretend_search("invoise");
    }),
    ("library-nothing", |s| {
        *s = library();
        s.library.pretend_search("zebra crossing");
    }),
    ("library-empty", |s| {
        *s = library();
        s.library.pretend(shelf(0), (0, 0));
    }),
    ("library-menu", |s| {
        *s = library();
        s.menu = Some(menu::State::pretend(s, 3, (560.0, 300.0)));
    }),
    ("deleting", |s| {
        *s = library();
        s.library.deleting = Some(3);
    }),
    ("deleting-dark", |s| {
        *s = dark(library());
        s.library.deleting = Some(3);
    }),
    ("viewer", |s| *s = viewer(0, false)),
    ("viewer-dark", |s| *s = dark(viewer(0, false))),
    ("viewer-objects", |s| *s = viewer(2, true)),
    ("viewer-objects-dark", |s| *s = dark(viewer(2, true))),
    ("viewer-reading", |s| *s = half_read()),
    ("viewer-reading-dark", |s| *s = dark(half_read())),
    ("viewer-reads-dark", |s| {
        *s = dark(half_read());
        s.viewer = s.viewer.take().map(|viewer| viewer.half(so_far(0)));
        s.act = Some(Box::new(|s, tx| read_on(s, 0, tx)));
    }),
    ("editor", |s| *s = editing(Tool::Arrow, None)),
    ("editor-dark", |s| *s = dark(editing(Tool::Arrow, None))),
    ("editor-shapes", |s| *s = with_shapes()),
    ("editor-shapes-dark", |s| *s = dark(with_shapes())),
    ("editor-draw-dark", |s| *s = dark(editing(Tool::Draw, None))),
    ("editor-crop", |s| *s = editing(Tool::Crop, Some(CROP))),
    ("editor-cropped", |s| *s = dark(editing(Tool::Move, Some(CROP)))),
    ("editor-leaving", |s| {
        *s = editing(Tool::Shape, None);
        s.editor.as_mut().unwrap().leaving = true;
    }),
    ("preset", |s| *s = editing_preset(1)),
    ("preset-dark", |s| *s = dark(editing_preset(1))),
    ("preset-custom", |s| *s = editing_preset(3)),
    ("preset-custom-dark", |s| *s = dark(editing_preset(3))),
    ("preset-jpg", |s| *s = editing_jpg()),
    ("preset-jpg-dark", |s| *s = dark(editing_jpg())),
    ("settings", |s| *s = on(View::Settings)),
    ("settings-dark", |s| *s = dark(on(View::Settings))),
    ("settings-listening", |s| {
        *s = on(View::Settings);
        s.settings.hotkeys.area.extend(["ctrl+shift+4", "ctrl+shift+printscreen", "f9"].map(String::from));
        s.listening = Some((Kind::Window, 0));
    }),
    ("settings-taken-dark", |s| {
        *s = dark(with_taken_hotkey());
        s.view = View::Settings;
        s.settings.hotkeys.area.push("ctrl+shift+4".into());
        s.listening = Some((Kind::Area, 1));
    }),
    ("settings-saving", |s| *s = settings_at(Section::Saving)),
    ("settings-saving-dark", |s| *s = dark(settings_at(Section::Saving))),
    ("settings-search", |s| *s = settings_at(Section::Search)),
    ("settings-search-dark", |s| {
        *s = dark(settings_at(Section::Search));
        s.settings.library.folders.push("C:/path/to/Old screenshots".into());
    }),
    ("settings-app", |s| *s = settings_at(Section::App)),
    ("settings-app-dark", |s| *s = dark(settings_at(Section::App))),
    ("lost", |s| *s = with_lost()),
    ("update", |s| *s = updating(None)),
    ("update-downloading", |s| *s = dark(updating(Some(Step::Downloading(Some(0.4)))))),
    ("window-menu", |s| {
        *s = app();
        s.window_menu = Some((700.0, 24.0));
    }),
    ("window-menu-dark", |s| {
        *s = dark(app());
        s.window_menu = Some((700.0, 24.0));
    }),
    ("native", |s| {
        *s = app();
        s.own_frame = false;
    }),
    // The window on its way open.
    ("opening", |s| {
        *s = dark(app());
        s.curtain = curtain::State::away();
    }),
    ("many", |s| {
        *s = library();
        s.library.pretend(shelf(10_000), (0, 0));
    }),
];
const CROP: Area = Area { x: 120, y: 90, width: 900, height: 560 };

// ── Pictures ──────────────────────────────
/// A picture being drawn, with what Mirage would say is written on it.
struct Sheet {
    picture: Picture,
    lines: Vec<Line>,
}

impl Sheet {
    fn new(color: [u8; 4]) -> Sheet {
        Sheet { picture: Picture::filled(SIZE.0, SIZE.1, color), lines: Vec::new() }
    }

    fn fill(&mut self, area: [u32; 4], color: [u8; 4]) {
        let [left, top, right, bottom] = area;
        for y in top..bottom.min(SIZE.1) {
            let at = ((y * SIZE.0 + left) * 4) as usize;
            let wide = (right.min(SIZE.0) - left) as usize * 4;
            self.picture.rgba[at..at + wide].as_chunks_mut::<4>().0.fill(color);
        }
    }

    fn write(&mut self, words: &str, at: (f32, f32), size: f32, color: [u8; 4]) {
        let (width, height) = fonts().measure(words, size);
        fonts().draw(&mut self.picture, words, at, size, color);
        let area = [at.0, at.1, at.0 + width, at.1 + height];
        self.lines.push(Line { text: words.into(), area, score: 0.95 });
    }
}

fn page(title: &str, body: &[&str]) -> Sheet {
    let mut sheet = Sheet::new([255, 255, 255, 255]);
    sheet.fill([0, 0, SIZE.0, 56], [241, 243, 246, 255]);
    sheet.write(title, (120.0, 110.0), 44.0, INK);
    for (at, line) in body.iter().enumerate() {
        sheet.write(line, (120.0, 220.0 + at as f32 * 52.0), 24.0, if at % 2 == 0 { INK } else { SOFT });
    }
    sheet
}

fn code(lines: &[&str]) -> Sheet {
    let mut sheet = Sheet::new([24, 26, 32, 255]);
    sheet.fill([0, 0, 64, SIZE.1], [33, 36, 44, 255]);
    let colors = [[214, 222, 235, 255], [130, 170, 255, 255], [195, 232, 141, 255], [199, 146, 234, 255]];
    for (at, line) in lines.iter().enumerate() {
        sheet.write(line, (110.0, 70.0 + at as f32 * 46.0), 24.0, colors[at % 4]);
    }
    sheet
}

/// A boat on the sea at sunset, in a few flat shapes.
fn sea() -> Sheet {
    let mut sheet = Sheet::new([255, 183, 130, 255]);
    for y in 0..470 {
        let share = |from: u8, to: u8| (f32::from(from) + (f32::from(to) - f32::from(from)) * y as f32 / 470.0) as u8;
        sheet.fill([0, y, SIZE.0, y + 1], [share(84, 255), share(96, 178), share(160, 120), 255]);
    }
    let middle = (860.0, 400.0);
    for y in 0..470_u32 {
        let half = (120.0_f32.powi(2) - (y as f32 - middle.1).powi(2)).max(0.0).sqrt();
        if half > 0.0 {
            sheet.fill([(middle.0 - half) as u32, y, (middle.0 + half) as u32, y + 1], [255, 236, 170, 255]);
        }
    }
    sheet.fill([0, 470, SIZE.0, SIZE.1], [39, 76, 119, 255]);
    for y in 0..90 {
        sheet.fill([300 + y, 480 + y, 700 - y, 481 + y], [198, 40, 40, 255]);
    }
    for y in 0..230 {
        sheet.fill([500, 240 + y, 502 + y * 2 / 3, 241 + y], [250, 250, 250, 255]);
    }
    sheet
}

fn draw(which: usize) -> (Picture, Reading) {
    let sheet = match which % SHOTS.len() {
        0 => page(
            "Invoice 2026/118",
            &[
                "Faktura za projekt strony",
                "Due 30 June 2026",
                "Design, 24 hours",
                "Hosting for a year",
                "Total: 4,820.00 zł",
            ],
        ),
        1 => code(&[
            "pub fn fold(text: &str) -> String {",
            "    text.chars().map(plain).collect()",
            "}",
            "",
            "/// The words of a text.",
            "pub fn words(text: &str) -> Words {",
            "    Words::new(fold(text))",
            "}",
        ]),
        2 => sea(),
        3 => page(
            "general",
            &["Kuba: the new build is up", "Ola: łódź looks great now", "Kuba: thanks! Any bugs?", "Ola: none so far"],
        ),
        4 => page("Rower miejski", &["Rama aluminiowa, 7 biegów", "Koła 28 cali", "Cena: 1 299 zł", "Dostawa w 2 dni"]),
        5 => {
            code(&["$ cargo test", "running 56 tests", "test search::finds_lodz ... ok", "test result: ok. 56 passed"])
        }
        6 => page(
            "Budget",
            &[
                "January    1,200    900",
                "February   1,350    870",
                "March      1,100    960",
                "April      1,480    910",
            ],
        ),
        _ => page(
            "Downloads",
            &[
                "report.pdf          2 MB",
                "photo.png           840 KB",
                "notes.txt           2 KB",
                "setup.exe           61 MB",
            ],
        ),
    };
    let mut lines = sheet.lines;
    lines.retain(|line| !line.text.is_empty());
    let object = |name: &str, area, score| Object { name: name.into(), area, score };
    let objects = match which % SHOTS.len() {
        2 => vec![
            object("red boat", [300.0, 236.0, 700.0, 572.0], 0.86),
            object("sun", [738.0, 278.0, 982.0, 472.0], 0.71),
            object("sea", [0.0, 470.0, 1280.0, 800.0], 0.64),
        ],
        4 => vec![object("bicycle", [120.0, 220.0, 640.0, 470.0], 0.6)],
        _ => Vec::new(),
    };
    // Not all of them are a whole screen: a tall one, a wide one and a tiny one.
    let (width, height) = match which % SHOTS.len() {
        3 => (560, 800),
        5 => (640, 270),
        7 => (150, 60),
        _ => SIZE,
    };
    let from = if which % SHOTS.len() == 7 { (110, 105) } else { (0, 0) };
    let part = Area { x: from.0, y: from.1, width, height };
    let picture = sheet.picture.crop(part).expect("it's inside");
    let (_, _, description, _) = SHOTS[which % SHOTS.len()];
    let scene = if which == 2 { "outdoor, sea, sunset" } else { "computer interface, screenshot" };
    (picture, Reading { lines, objects, scene: scene.into(), description: description.into() })
}

/// Each made-up screenshot, drawn once.
static DRAWN: LazyLock<Vec<(Picture, Reading)>> = LazyLock::new(|| (0..SHOTS.len()).map(draw).collect());

/// A made-up screenshot.
pub fn screenshot(which: usize) -> Picture {
    DRAWN[which % SHOTS.len()].0.clone()
}

// ── Private helpers ───────────────────────
fn entries(count: usize) -> Vec<Entry> {
    let newest = Local.with_ymd_and_hms(2026, 6, 15, 14, 5, 9).unwrap().timestamp();
    let entry = |at: usize| {
        let (app, title, description, tags) = SHOTS[at % SHOTS.len()];
        let taken = newest - at as i64 * 5_400;
        Entry {
            id: at as i64 + 1,
            path: PathBuf::from(format!("{FOLDER}/2026/06/{app}_{at:05}.png")),
            bytes: 184_320 + at as u64 * 913,
            modified: taken * 1000,
            taken,
            width: DRAWN[at % SHOTS.len()].0.width,
            height: DRAWN[at % SHOTS.len()].0.height,
            app: app.into(),
            title: title.into(),
            state: catalog::State::Read,
            description: description.into(),
            tags: tags.iter().map(ToString::to_string).collect(),
        }
    };
    (0..count).map(entry).collect()
}

fn shelf(count: usize) -> Library {
    let readings = |each: &mut dyn FnMut(i64, &str, &str)| {
        for at in 0..count {
            let reading = &DRAWN[at % SHOTS.len()].1;
            let objects: Vec<&str> = reading.objects.iter().map(|object| object.name.as_str()).collect();
            each(at as i64 + 1, &reading.text(), &objects.join("\n"));
        }
        Ok(())
    };
    Library::new(entries(count), readings).expect("made up")
}

fn dark(mut s: App) -> App {
    s.settings.look.theme = Theme::Dark;
    s
}

fn on(view: View) -> App {
    App { view, ..app() }
}

fn first_run() -> App {
    let mut s = app();
    s.settings.library = Default::default();
    s
}

fn editing_preset(id: u32) -> App {
    let mut s = app();
    s.presets.editing = Some(id);
    crate::presets::poll(&mut s);
    s
}

/// The only preset there is, for JPG files in a folder of its own.
fn editing_jpg() -> App {
    let mut s = editing_preset(2);
    s.settings.presets.retain(|preset| preset.id == 2);
    (s.settings.presets[0].format, s.settings.presets[0].quality) = (Format::Jpg, 85);
    s
}

fn settings_at(section: Section) -> App {
    let mut s = on(View::Settings);
    s.settings_page.section = section;
    s
}

fn updating(step: Option<Step>) -> App {
    let mut s = app();
    (s.update.can_update, s.update.latest, s.update.step) = (true, Some("0.2.0".into()), step);
    s
}

// ── Public API ────────────────────────────
/// Makes `dir` a data folder with `count` screenshots, for trying the app: unlike a scene it saves, reads and searches for
/// real. One that has settings stays as it is.
pub fn sample(dir: &Path, count: usize) {
    if dir.join("settings.json").exists() {
        return;
    }
    let folder = dir.join("Screenshots");
    std::fs::create_dir_all(&folder).expect("a folder for the sample");
    let mut settings = Settings::default();
    settings.move_to(folder);
    settings.library.ready = true;
    let preset = settings.in_use();
    settings.mirage.rules = vec![Rule { find: "faktura".into(), tag: "invoice".into() }];
    let mut catalog = Catalog::open(dir).expect("the sample's catalog");
    for at in 0..count {
        let (app, title, ..) = SHOTS[at % SHOTS.len()];
        let taken = Local::now() - chrono::Duration::minutes(at as i64 * 90);
        let picture = &DRAWN[at % SHOTS.len()].0;
        let (width, height) = (picture.width, picture.height);
        let shot = names::Shot { taken, app: app.into(), title: title.into(), width, height };
        let saved = save::save(picture, &preset, &shot, dir).expect("a screenshot of the sample");
        // As if just taken, so Mirage reads them. Thousands are for seeing the library, and wait to be asked for.
        if count <= 100 {
            library::add(&mut catalog, &saved.path, &shot, true, &settings.mirage.rules)
                .expect("its place in the catalog");
        }
    }
    settings::save(dir, &settings).expect("the sample's settings");
}

/// The app with presets, rules and a library, on the Capture page.
pub fn app() -> App {
    let presets = vec![
        Preset::default(),
        Preset {
            id: 2,
            name: "Invoices".into(),
            folder: "C:/path/to/Documents/Invoices".into(),
            pattern: "{year}/{title}".into(),
            ..Preset::default()
        },
        Preset {
            id: 3,
            name: "Bug reports".into(),
            folder: "C:/path/to/Bugs".into(),
            pattern: "{date}/{app}_{time}".into(),
            format: Format::Webp,
            quality: 80,
        },
    ];
    let mut settings = Settings { presets, ..Settings::default() };
    settings.move_to(FOLDER.into());
    settings.look.theme = Theme::Light;
    settings.library.ready = true;
    settings.mirage.rules = vec![Rule { find: "faktura".into(), tag: "invoice".into() }];
    let mut s = App::new(Jobs::default(), settings, true);
    s.standing = Some(std::array::from_fn(|_| vec![Standing::Works]));
    s.library.pretend(shelf(SHOTS.len()), (0, 0));
    for entry in entries(SHOTS.len()) {
        let small = crate::pictures::small(&DRAWN[entry.id as usize - 1].0);
        s.pictures.put((entry.path, entry.modified), small);
    }
    s
}

pub fn library() -> App {
    on(View::Library)
}

pub fn viewer(which: usize, boxes: bool) -> App {
    let mut s = library();
    let entry = s.library.entry(which as i64 + 1).expect("made up").clone();
    let (picture, reading) = &DRAWN[which];
    s.viewer = Some(viewer::State::pretend(&entry, picture, reading.clone(), boxes));
    s
}

/// What Mirage knows of the first screenshot after so many pieces: the objects and what it takes it for, then its text.
pub fn so_far(step: usize) -> Reading {
    let mut reading = DRAWN[0].1.clone();
    reading.objects = vec![Object { name: "invoice".into(), area: [60.0, 90.0, 900.0, 520.0], score: 0.8 }];
    reading.lines.truncate(step.saturating_sub(1) * 2);
    if step == 0 { Reading::default() } else { reading }
}

/// The first screenshot open while Mirage is halfway through it.
pub fn half_read() -> App {
    let mut s = viewer(0, false);
    s.viewer = s.viewer.take().map(|viewer| viewer.half(so_far(2)));
    s
}

/// Goes on reading it, a piece every quarter of a second, to its end.
fn read_on(s: &mut App, step: usize, tx: &mut Tx) {
    if tx.clock() >= 0.25 * step as f64 {
        if step == 4 {
            let viewer = s.viewer.as_mut().expect("it's open");
            return viewer.finish(so_far(step), tx);
        }
        viewer::reads(s, 1, so_far(step).into(), tx);
        return read_on(s, step + 1, tx);
    }
    s.act = Some(Box::new(move |s, tx| read_on(s, step, tx)));
    crate::wake::Wake::Viewer.after(tx, 0.02);
}

pub fn editing(tool: Tool, crop: Option<Area>) -> App {
    let mut s = library();
    let red = [229, 57, 53, 255];
    let marks = vec![
        Mark::Shape {
            shape: Shape::Box,
            from: (104.0, 420.0),
            to: (560.0, 470.0),
            color: red,
            width: 5.0,
            filled: false,
        },
        Mark::Arrow { from: (820.0, 300.0), to: (580.0, 432.0), color: red, width: 6.0 },
        Mark::Text { at: (700.0, 240.0), words: "Pay this one".into(), color: red, size: 36.0 },
        Mark::Blur { from: (112.0, 214.0), to: (420.0, 256.0) },
    ];
    let path = format!("{FOLDER}/2026/06/Firefox_00000.png").into();
    s.editor = Some(editor::State::pretend(screenshot(0), path, marks, tool, crop));
    s
}

/// Every shape, empty over filled over see-through, and a line by hand.
fn with_shapes() -> App {
    let mut s = editing(Tool::Shape, None);
    let mut marks = Vec::new();
    let shapes = [Shape::Box, Shape::Circle, Shape::Triangle, Shape::Diamond, Shape::Line];
    let kinds = [([229, 57, 53, 255], false), ([33, 118, 255, 255], true), ([250, 190, 10, 90], true)];
    for (row, (color, filled)) in kinds.into_iter().enumerate() {
        for (column, shape) in shapes.into_iter().enumerate() {
            let from = (90.0 + column as f32 * 220.0, 90.0 + row as f32 * 180.0);
            let to = (from.0 + 170.0, from.1 + 130.0);
            let filled = filled && shape.closed();
            marks.push(Mark::Shape { shape, from, to, color, width: 6.0, filled });
        }
    }
    let wave = |x: u8| (90.0 + f32::from(x) * 35.0, 690.0 + (f32::from(x) * 0.9).sin() * 40.0);
    marks.push(Mark::Pen { points: (0..30).map(wave).collect(), color: [47, 158, 68, 255], width: 8.0 });
    let path = format!("{FOLDER}/2026/06/Firefox_00000.png").into();
    s.editor = Some(editor::State::pretend(screenshot(0), path, marks, Tool::Shape, None));
    s
}

/// Greenshot has the first hotkey.
pub fn with_taken_hotkey() -> App {
    let mut s = app();
    let taken = |free: &str| Standing::Taken { by: Some("Greenshot"), free: Some(free.into()) };
    let works = || vec![Standing::Works];
    s.standing = Some([vec![taken("ctrl+shift+1")], vec![taken("ctrl+shift+2")], works(), works()]);
    s
}

/// A screenshot that couldn't be saved anywhere.
pub fn with_lost() -> App {
    let mut s = app();
    let (width, height) = SIZE;
    let about = names::Shot { taken: Local::now(), app: "Firefox".into(), title: String::new(), width, height };
    s.shots.lost.push(Shot { picture: Arc::new(screenshot(0)), about });
    s.shots.why = "The disk is full.".into();
    s
}

/// The window's logic on `state`, without a window: its first frame is drawn.
#[cfg(test)]
pub fn window(state: App) -> iro_ui::rune::Runtime<App> {
    use iro_ui::rune::{Env, Runtime};
    let mut rt = Runtime::new(state, crate::shell::view, crate::SIZE, Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

#[cfg(test)]
pub fn focused(rt: &mut iro_ui::rune::Runtime<App>) -> Option<String> {
    let mut key = None;
    rt.update(|_, tx| key = tx.focused().map(str::to_string));
    key
}
