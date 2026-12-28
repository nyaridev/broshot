//! Overlay: the window with the frozen screen, over every monitor. It's plain Windows, not Rune: it opens in a few
//! milliseconds, needs nothing while it's closed, and works in pixels across monitors of any scale
//! (docs/adr/0002-capture-on-its-own-thread.md).

// ── Imports ───────────────────────────────
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::sync::Once;

use broshot_core::{Area, Picture};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, DIB_RGB_COLORS, EndPaint, InvalidateRect, PAINTSTRUCT, SetDIBitsToDevice, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_MOUSE, ReleaseCapture, SendInput, SetCapture, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, HWND_TOPMOST, IDC_CROSS, LoadCursorW,
    RegisterClassW, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetCursor, SetCursorPos, SetForegroundWindow,
    SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::paint::Paint;
use super::screens::layout;
use super::select::{Input, Outcome, Select};

// ── Constants ─────────────────────────────
/// The window's class and title, which the tests find it by.
pub const NAME: &str = "BroshotSelection";

// ── State ─────────────────────────────────
/// What the window shows.
struct Shown {
    paint: Paint,
    select: Select,
    /// Each screen's scale, in the order `select` has them.
    scales: Vec<f32>,
    /// Where the window is on the desktop.
    at: (i32, i32),
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    /// How the selection ended: with an area, or without; none while it goes on.
    static ENDED: Cell<Option<Option<Area>>> = const { Cell::new(None) };
}

pub struct Overlay(HWND);

// ── Private helpers ───────────────────────
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

impl Shown {
    /// Draws the selection as it is; gives what changed on the picture.
    fn draw(&mut self) -> Area {
        let screen = self.select.screen();
        let at = self.select.screens.iter().position(|one| *one == screen).unwrap_or(0);
        self.paint.draw(&self.select, self.scales.get(at).copied().unwrap_or(1.0))
    }

    /// Puts `part` of the picture into the window.
    fn put(&self, window: HWND) {
        let mut about = PAINTSTRUCT::default();
        // SAFETY: the rows from the painted part's top to its bottom are in the picture, which is as large as the window.
        unsafe {
            let onto = BeginPaint(window, &mut about);
            let RECT { left, top, right, bottom } = about.rcPaint;
            let picture = &self.paint.shown;
            let (top, bottom) = (top.max(0), bottom.min(picture.height as i32));
            if bottom > top && right > left {
                let rows = &picture.rgba[top as usize * picture.width as usize * 4..];
                let high = bottom.abs_diff(top);
                let layout = layout(picture.width, high);
                let bits = rows.as_ptr().cast();
                let wide = right.abs_diff(left);
                SetDIBitsToDevice(onto, left, top, wide, high, left, 0, 0, high, bits, &layout, DIB_RGB_COLORS);
            }
            EndPaint(window, &about);
        }
    }
}

fn hear(window: HWND, input: Input) {
    // A message Windows sends from within one of the calls below finds it taken, and is about nothing new.
    let outcome = SHOWN.with(|shown| {
        let mut shown = shown.try_borrow_mut().ok()?;
        let shown = shown.as_mut()?;
        let outcome = shown.select.hear(input);
        let changed = matches!(outcome, Outcome::Changed | Outcome::Pointer(_)).then(|| shown.draw());
        Some((outcome, changed, shown.at))
    });
    let Some((outcome, changed, at)) = outcome else { return };
    if let Some(area) = changed {
        let part = RECT { left: area.x, top: area.y, right: area.right(), bottom: area.bottom() };
        // SAFETY: a live window of this thread and a local that outlives the call.
        unsafe { InvalidateRect(window, &part, 0) };
    }
    match outcome {
        // SAFETY: takes two numbers.
        Outcome::Pointer(to) => _ = unsafe { SetCursorPos(to.0 + at.0, to.1 + at.1) },
        Outcome::Take(area) => ENDED.set(Some(Some(area))),
        Outcome::Cancel => ENDED.set(Some(None)),
        Outcome::Nothing | Outcome::Changed => {}
    }
}

fn point(lparam: LPARAM) -> (i32, i32) {
    (i32::from(lparam as i16), i32::from((lparam >> 16) as i16))
}

fn key(key: WPARAM) -> Option<Input> {
    // SAFETY: asks for a number.
    let far = !cfg!(test) && unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
    Some(match key as u16 {
        VK_ESCAPE => Input::Cancel,
        VK_RETURN | VK_SPACE => Input::Enter,
        VK_LEFT => Input::Arrow(-1, 0, far),
        VK_RIGHT => Input::Arrow(1, 0, far),
        VK_UP => Input::Arrow(0, -1, far),
        VK_DOWN => Input::Arrow(0, 1, far),
        _ => return None,
    })
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: `window` is the live window the message is for.
    unsafe {
        match message {
            WM_PAINT => {
                SHOWN.with(|shown| {
                    if let Ok(shown) = shown.try_borrow()
                        && let Some(shown) = &*shown
                    {
                        shown.put(window);
                    }
                });
            }
            WM_ERASEBKGND => return 1,
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(null_mut(), IDC_CROSS));
                return 1;
            }
            WM_MOUSEMOVE => hear(window, Input::Move(point(lparam))),
            WM_LBUTTONDOWN => {
                // A drag goes on past the window's edge.
                SetCapture(window);
                hear(window, Input::Move(point(lparam)));
                hear(window, Input::Press);
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                hear(window, Input::Move(point(lparam)));
                hear(window, Input::Release);
            }
            WM_KEYDOWN => {
                if let Some(input) = key(wparam) {
                    hear(window, input);
                }
            }
            // Another window came to the front, or the screens changed: the frozen picture must not stay over it.
            WM_ACTIVATE if (wparam & 0xFFFF) as u32 == WA_INACTIVE => hear(window, Input::Cancel),
            WM_RBUTTONUP | WM_CLOSE | WM_DISPLAYCHANGE => hear(window, Input::Cancel),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        0
    }
}

// ── Public API ────────────────────────────
/// How the open selection ended, once it did: with an area of the picture, or without.
pub fn ended() -> Option<Option<Area>> {
    ENDED.take()
}

impl Overlay {
    /// Shows the frozen screen with its top left at `at` on the desktop, and gives it the keyboard.
    pub fn open(paint: Paint, select: Select, scales: Vec<f32>, at: (i32, i32)) -> Result<Overlay, String> {
        static CLASS: Once = Once::new();
        let name = wide(NAME);
        let (width, height) = (paint.shown.width as i32, paint.shown.height as i32);
        ENDED.set(None);
        let mut shown = Shown { paint, select, scales, at };
        shown.draw();
        SHOWN.set(Some(shown));
        // SAFETY: the texts end in a zero and outlive their calls, and `procedure` is part of this program.
        unsafe {
            let program = GetModuleHandleW(null());
            CLASS.call_once(|| {
                let class = WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: program,
                    lpszClassName: name.as_ptr(),
                    ..Default::default()
                };
                RegisterClassW(&class);
            });
            let (style, x, y) = (WS_EX_TOPMOST | WS_EX_TOOLWINDOW, at.0, at.1);
            let (none, own) = (null_mut(), name.as_ptr());
            let window = CreateWindowExW(style, own, own, WS_POPUP, x, y, width, height, none, none, program, null());
            if window.is_null() {
                SHOWN.set(None);
                return Err(format!("The selection didn't open: {}", std::io::Error::last_os_error()));
            }
            // It's there at once, without Windows' own fade.
            let still = 1_i32;
            DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED as u32, (&raw const still).cast(), 4);
            ShowWindow(window, SW_SHOWNA);
            SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            UpdateWindow(window);

            if SetForegroundWindow(window) == 0 || GetForegroundWindow() != window {
                // Windows only lets the program that had the last input come forward. A hotkey is one; a start from a
                // command isn't, and this input that does nothing makes up for it.
                let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
                SendInput(1, &nothing, size_of::<INPUT>() as i32);
                SetForegroundWindow(window);
            }
            Ok(Overlay(window))
        }
    }

    /// Takes the window away and gives back the picture as it was frozen.
    pub fn close(self) -> Picture {
        // SAFETY: made in `open`, on this thread. Taking it away says it's no longer active, which is nothing to hear
        // any more: what it shows is gone first.
        let shown = SHOWN.take();
        unsafe { DestroyWindow(self.0) };
        ENDED.set(None);
        shown.map(|shown| shown.paint.into_picture()).unwrap_or_default()
    }
}
