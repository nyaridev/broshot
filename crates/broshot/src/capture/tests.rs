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
    FindWindowW, PostMessageW, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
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
        let name: Vec<u16> = overlay::NAME.encode_utf16().chain([0]).collect();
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

fn post(window: HWND, message: u32, wparam: usize, (x, y): (i32, i32)) {
    // SAFETY: a window that closed meanwhile only answers no.
    unsafe { PostMessageW(window, message, wparam, (y << 16 | x) as LPARAM) };
}

/// One after the other: a desktop has one selection at a time.
#[test]
fn a_selection_from_the_first_key_to_the_picture() {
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

    // Again, only with the keyboard.
    hidden.captures.take(Kind::Area);
    let window = hidden.window(true);
    post(window, WM_MOUSEMOVE, 0, (100, 100));
    for key in [VK_RETURN, VK_RIGHT, VK_RIGHT, VK_RETURN] {
        post(window, WM_KEYDOWN, usize::from(key), (0, 0));
    }
    assert_eq!(hidden.taken().selected, Some(Area { x: 100, y: 100, width: 3, height: 1 }));

    // Escape takes nothing, and the next one opens all the same.
    hidden.captures.take(Kind::Area);
    post(hidden.window(true), WM_KEYDOWN, usize::from(VK_ESCAPE), (0, 0));
    assert!(matches!(hidden.events.recv_timeout(WAIT), Ok(Event::Cancelled)));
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

/// `cargo test --release -p broshot how_soon -- --ignored --nocapture`; the time to take the real screen comes on top
/// (`the_real_screens`).
#[test]
#[ignore = "measures"]
fn how_soon_a_selection_opens_on_a_4k_screen() {
    hide();
    let desktop = paint::tests::desktop(3840, 2160);
    let ink = Ink::new(true);
    // On a desktop nobody sees, Windows takes 2 seconds to refuse to bring the third one to the front.
    for _ in 0..2 {
        let start = Instant::now();
        let paint = Paint::new(desktop.clone(), ink.clone());
        let ready = start.elapsed();
        let mut select = paint::tests::select(&desktop, false);
        let overlay = Overlay::open(paint, select.clone(), vec![1.5], (0, 0)).unwrap();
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
