//! The whole way of a capture, with the real thread and the real window, on a desktop of its own that nobody sees. A
//! picture stands in for the screen and no hotkey is registered.

use std::ptr::null;
use std::sync::LazyLock;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{GENERIC_ALL, HWND, LPARAM};
use windows_sys::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN, VK_RIGHT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetLayeredWindowAttributes, PostMessageW, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
};

use super::*;

const WAIT: Duration = Duration::from_secs(10);

/// A thread like the app's, on a hidden desktop.
struct Hidden {
    captures: Captures,
    events: Receiver<Event>,
    _folder: tempfile::TempDir,
    desktop: Picture,
}

/// One test after the other: a desktop has one selection at a time.
pub fn turn() -> impl Drop {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Puts the calling thread on the tests' own desktop. The capture thread does it too, so no test ever shows a selection.
pub fn hide() {
    static DESKTOP: LazyLock<usize> = LazyLock::new(|| {
        let name: Vec<u16> = format!("broshot-tests-{}\0", std::process::id()).encode_utf16().collect();
        // SAFETY: the name ends in a zero and outlives the call.
        let desktop = unsafe { CreateDesktopW(name.as_ptr(), null(), null(), 0, GENERIC_ALL, null()) };
        assert!(!desktop.is_null(), "no hidden desktop: {}", std::io::Error::last_os_error());
        desktop.expose_provenance()
    });
    // SAFETY: a desktop that's never closed; a thread that already has a window only gets an error.
    let hidden = unsafe { SetThreadDesktop(std::ptr::with_exposed_provenance_mut(*DESKTOP)) };
    assert!(hidden != 0, "the test must not show on the screen: {}", std::io::Error::last_os_error());
}

impl Hidden {
    fn new(width: u32, height: u32, capture: settings::Capture) -> Hidden {
        let folder = tempfile::tempdir().unwrap();
        let desktop = upright(paint::tests::desktop(width, height));
        let file = folder.path().join("screen.png");
        std::fs::write(&file, desktop.encode(broshot_core::picture::Format::Png, 90).unwrap()).unwrap();
        let (tell, events) = channel();
        let config = Config { capture, hotkeys: None, theme: Theme::Dark };
        hide();
        let captures = Captures::start(config, Some(file), move |event| _ = tell.send(event)).unwrap();
        Hidden { captures, events, _folder: folder, desktop }
    }

    /// The selection's window, once it's there; none once it's gone.
    fn window(&self, open: bool) -> HWND {
        self.named(overlay::NAME, open)
    }

    fn named(&self, name: &str, open: bool) -> HWND {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let start = Instant::now();
        loop {
            // SAFETY: both texts end in a zero.
            let window = unsafe { FindWindowW(name.as_ptr(), name.as_ptr()) };
            if window.is_null() != open {
                return window;
            }
            assert!(start.elapsed() < WAIT, "the selection isn't {}", if open { "open" } else { "gone" });
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn taken(&self) -> Taken {
        match self.events.recv_timeout(WAIT) {
            Ok(Event::Taken(taken)) => *taken,
            Ok(Event::Failed(why)) => panic!("{why}"),
            _ => panic!("nothing was taken"),
        }
    }
}

/// The selection's own thread, without the capture's: how solid each window is while it comes and goes.
#[test]
fn a_selection_fades_in_and_out_and_none_does_when_nothing_may_move() {
    let _turn = turn();
    hide();
    let picture = paint::tests::desktop(640, 400);
    let mut frames = Vec::new();
    for fades in [true, false] {
        let stage = Stage { fades, ..stage() };
        let select = paint::tests::select(&picture, false);
        let overlay = Overlay::open(Paint::new(picture.clone(), Ink::new(true)), select, stage).unwrap();
        let pace = Pace::new();
        let run = |window: HWND, goes_on: &dyn Fn() -> bool| {
            let mut seen = vec![solid(window)];
            while goes_on() {
                pace.wait(overlay::due());
                // SAFETY: a message of this thread's queue.
                step(|message| _ = unsafe { DispatchMessageW(message) });
                seen.extend(Some(solid(window)).filter(|now| *now != 0));
            }
            seen
        };
        frames.push(run(overlay.window(), &|| overlay::due().is_some()));
        let under = overlay.under();
        assert_eq!(under.is_null(), !fades);
        overlay.close();
        frames.push(run(under, &overlay::is_leaving));
    }
    let [comes, goes, at_once, gone_at_once] = &frames[..] else { panic!() };
    assert!(comes[0] == 1 && comes.is_sorted() && comes.last() == Some(&255), "{comes:?}");
    assert!(goes[0] == 255 && goes.is_sorted_by(|a, b| a >= b) && goes.last().unwrap() < &60, "{goes:?}");
    assert!(comes.len() > 4 && goes.len() > 4, "{comes:?} {goes:?}");
    assert_eq!((at_once, gone_at_once), (&vec![255], &vec![0]));
}

/// How solid a window is; 0 for one that's gone.
fn solid(window: HWND) -> u8 {
    let mut share = 0;
    // SAFETY: a local that outlives the call; a window that's gone only answers no.
    unsafe { GetLayeredWindowAttributes(window, null_mut(), &mut share, null_mut()) };
    share
}

fn post(window: HWND, message: u32, wparam: usize, (x, y): (i32, i32)) {
    // SAFETY: a window that closed meanwhile only answers no.
    unsafe { PostMessageW(window, message, wparam, (y << 16 | x) as LPARAM) };
}

#[test]
fn a_selection_from_the_first_key_to_the_picture() {
    let _turn = turn();
    let hidden = Hidden::new(1280, 800, settings::Capture::default());

    hidden.captures.take(Kind::Area);
    let window = hidden.window(true);
    post(window, WM_MOUSEMOVE, 0, (200, 150));
    post(window, WM_LBUTTONDOWN, 1, (200, 150));
    post(window, WM_MOUSEMOVE, 1, (500, 400));
    post(window, WM_LBUTTONUP, 0, (599, 449));
    let taken = hidden.taken();
    let area = Area { x: 200, y: 150, width: 400, height: 300 };
    assert_eq!(taken.picture, hidden.desktop.crop(area).unwrap(), "exactly what was on the screen");
    assert_eq!((taken.selected, taken.shot.width, taken.shot.height), (Some(area), 400, 300));
    hidden.window(false);

    // Again, only with the keyboard.
    hidden.captures.take(Kind::Area);
    let window = hidden.window(true);
    post(window, WM_MOUSEMOVE, 0, (100, 100));
    for key in [VK_RETURN, VK_RIGHT, VK_RIGHT, VK_RETURN] {
        post(window, WM_KEYDOWN, usize::from(key), (0, 0));
    }
    assert_eq!(hidden.taken().selected, Some(Area { x: 100, y: 100, width: 3, height: 1 }));
    hidden.window(false);

    // Escape takes nothing, and the next one opens all the same.
    hidden.captures.take(Kind::Area);
    post(hidden.window(true), WM_KEYDOWN, usize::from(VK_ESCAPE), (0, 0));
    assert!(matches!(hidden.events.recv_timeout(WAIT), Ok(Event::Cancelled)));
    hidden.window(false);
    // What's left of it fades by itself, and nothing stays on the screen.
    hidden.named(overlay::UNDER, false);
    hidden.captures.take(Kind::Screen);
    let taken = hidden.taken();
    assert_eq!((taken.picture, taken.selected), (hidden.desktop.clone(), None));

    // The last area, now that there is one, and after a delay.
    let capture = settings::Capture { last: Some(area), delay: 1, ..Default::default() };
    hidden.captures.follow(Config { capture, hotkeys: None, theme: Theme::Light });
    let start = Instant::now();
    hidden.captures.take(Kind::Again);
    assert_eq!(hidden.taken().picture, hidden.desktop.crop(area).unwrap());
    assert!(start.elapsed() >= Duration::from_millis(900));
}

/// The first two are quick whatever happens: getting text input ready only holds up those after.
#[test]
fn every_selection_is_there_at_once() {
    let _turn = turn();
    let hidden = Hidden::new(1280, 800, settings::Capture::default());
    for round in 0..4 {
        hidden.captures.take(Kind::Window);
        let start = Instant::now();
        let window = hidden.window(true);
        while solid(window) < 255 {
            assert!(start.elapsed() < Duration::from_secs(1), "round {round}: {} after a second", solid(window));
            std::thread::sleep(Duration::from_millis(5));
        }
        post(window, WM_KEYDOWN, usize::from(VK_ESCAPE), (0, 0));
        assert!(matches!(hidden.events.recv_timeout(WAIT), Ok(Event::Cancelled)));
        hidden.window(false);
    }
}

/// A 4K screen's.
fn stage() -> Stage {
    Stage { scales: vec![1.5], at: (0, 0), frame: Duration::from_secs(1) / 60, fades: true }
}

/// `cargo test --release -p broshot how_soon -- --ignored --nocapture`; the time to take the real screen comes on top
/// (`the_real_screens`).
#[test]
#[ignore = "measures"]
fn how_soon_a_selection_opens_on_a_4k_screen() {
    hide();
    let desktop = paint::tests::desktop(3840, 2160);
    let ink = Ink::new(true);
    // This isn't the capture thread, so Windows gets text input ready for it: the third one would take 2 seconds.
    for _ in 0..2 {
        let start = Instant::now();
        let paint = Paint::new(desktop.clone(), ink.clone());
        let ready = start.elapsed();
        let mut select = paint::tests::select(&desktop, false);
        let overlay = Overlay::open(paint, select.clone(), stage()).unwrap();
        println!("dimmed in {ready:?}, open in {:?}", start.elapsed());
        overlay.close();
        let mut paint = Paint::new(desktop.clone(), ink.clone());
        select.hear(select::Input::Press);
        let start = Instant::now();
        for step in 0..60 {
            select.hear(select::Input::Move((400 + step * 50, 300 + step * 30)));
            paint.draw(&select, 1.5);
        }
        println!("a step of a drag draws in {:?}", start.elapsed() / 60);
    }
}
