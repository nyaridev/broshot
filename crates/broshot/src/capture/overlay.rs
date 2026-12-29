//! Overlay: the window with the frozen screen, over every monitor. It's plain Windows, not Rune: it opens in a few
//! milliseconds, needs nothing while it's closed, and works in pixels across monitors of any scale
//! (docs/adr/0002-capture-on-its-own-thread.md).
//!
//! It shows its own pictures, one for each frame of the screen, and never waits for Windows to ask for one: Windows does
//! that only when no input waits, and a quick mouse always has some.
//!
//! It comes and goes as a fade that Windows makes, by how solid the window is, so it's smooth however busy the PC is. The
//! frozen screen as it was lies under it meanwhile; after the end that window alone fades away, without taking anything
//! the user does.

// ── Imports ───────────────────────────────
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use broshot_core::{Area, Picture};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmFlush, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, DIB_RGB_COLORS, EndPaint, GdiFlush, GetDC, HDC, PAINTSTRUCT, ReleaseDC, SetDIBitsToDevice, ValidateRect,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_MOUSE, ReleaseCapture, SendInput, SetCapture, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, HWND_TOPMOST, IDC_CROSS, LWA_ALPHA,
    LoadCursorW, RegisterClassW, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetCursor,
    SetCursorPos, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE,
    WM_CLOSE, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSW, WNDPROC, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use super::paint::Paint;
use super::screens::layout;
use super::select::{Input, Outcome, Select};

// ── Constants ─────────────────────────────
/// The window's class and title, which the tests find it by, and those of the one under it.
pub const NAME: &str = "BroshotSelection";
pub const UNDER: &str = "BroshotSelectionUnder";
/// How long the selection takes to be there, and to be gone.
const COMES: Duration = Duration::from_millis(140);
const GOES: Duration = Duration::from_millis(130);
const SOLID: u8 = 255;

// ── State ─────────────────────────────────
/// What was picked: an area of the picture, or the window at a place in the list.
#[derive(Clone, Copy)]
pub enum Picked {
    Area(Area),
    Window(usize),
}

/// How the selection is shown.
pub struct Stage {
    /// Each screen's scale, in the order `Select` has them.
    pub scales: Vec<f32>,
    /// Where the window is on the desktop.
    pub at: (i32, i32),
    /// How long one picture stays on the quickest screen.
    pub frame: Duration,
    /// It comes and goes as a fade.
    pub fades: bool,
}

/// What the window shows.
struct Shown {
    paint: Paint,
    select: Select,
    stage: Stage,
    window: HWND,
    under: HWND,
    /// Since when it's coming, while it is.
    comes: Option<Instant>,
    /// Something isn't drawn yet.
    changed: bool,
    /// When it was drawn last.
    last: Instant,
}

/// What's left of a selection that ended: a window that fades.
#[derive(Clone, Copy)]
struct Leaving {
    window: HWND,
    since: Instant,
    /// How solid it was then.
    from: u8,
    last: Instant,
    frame: Duration,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    static LEAVING: Cell<Option<Leaving>> = const { Cell::new(None) };
    /// How the selection ended: with something picked, or without; none while it goes on.
    static ENDED: Cell<Option<Option<Picked>>> = const { Cell::new(None) };
}

pub struct Overlay(HWND);

// ── Private helpers ───────────────────────
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// How far a fade is after `gone` of `whole`, 0 to 1: quick at first, then calm.
fn eased(gone: Duration, whole: Duration) -> f32 {
    let left = 1.0 - (gone.as_secs_f32() / whole.as_secs_f32()).min(1.0);
    1.0 - left * left
}

/// How solid a window that comes is by now.
pub fn risen(gone: Duration) -> u8 {
    // Never quite nothing: the mouse goes through a window that isn't there.
    (eased(gone, COMES) * f32::from(SOLID)).round().max(1.0) as u8
}

fn solid(window: HWND, share: u8) {
    // SAFETY: a window of this thread, made for this.
    unsafe { SetLayeredWindowAttributes(window, 0, share, LWA_ALPHA) };
}

/// Puts `part` of `picture`, which is as large as the window, on it.
fn put(onto: HDC, picture: &Picture, part: Area) {
    let Some(part) = part.within(picture.area()) else { return };
    let rows = &picture.rgba[part.y as usize * picture.width as usize * 4..];
    let (Area { x, y, width, height }, layout) = (part, layout(picture.width, part.height));
    let bits = rows.as_ptr().cast();
    // SAFETY: the rows from the part's top to its bottom are in the picture.
    unsafe { SetDIBitsToDevice(onto, x, y, width, height, x, 0, 0, height, bits, &layout, DIB_RGB_COLORS) };
}

/// Shows `parts` of `picture` on `window` now.
fn show(window: HWND, picture: &Picture, parts: &[Area]) {
    // SAFETY: a live window of this thread, whose place to draw is given back.
    unsafe {
        let onto = GetDC(window);
        parts.iter().for_each(|part| put(onto, picture, *part));
        GdiFlush();
        ReleaseDC(window, onto);
    }
}

/// All of it, on a window that just came: Windows needn't ask for it.
fn fill(window: HWND, picture: &Picture) {
    show(window, picture, &[picture.area()]);
    // SAFETY: a live window of this thread.
    unsafe { ValidateRect(window, null()) };
}

impl Shown {
    /// Draws the selection as it is; gives what changed on the picture.
    fn draw(&mut self) -> Vec<Area> {
        let screen = self.select.screen();
        let at = self.select.screens.iter().position(|one| *one == screen).unwrap_or(0);
        self.paint.draw(&self.select, self.stage.scales.get(at).copied().unwrap_or(1.0))
    }

    /// Does what's due in this frame.
    fn frame(&mut self) {
        self.last = Instant::now();
        if std::mem::take(&mut self.changed) {
            let parts = self.draw();
            show(self.window, &self.paint.shown, &parts);
            #[cfg(test)]
            super::measure::shown(self.select.pointer);
        }
        let Some(since) = self.comes else { return };
        let share = risen(since.elapsed());
        solid(self.window, share);
        if share == SOLID {
            self.comes = None;
            // Nothing of it is seen any more.
            // SAFETY: a window of this thread.
            unsafe { ShowWindow(self.under, SW_HIDE) };
        }
    }
}

fn hear(window: HWND, input: Input) {
    // A message Windows sends from within one of the calls below finds it taken, and is about nothing new.
    let outcome = SHOWN.with(|shown| {
        let mut shown = shown.try_borrow_mut().ok()?;
        let shown = shown.as_mut().filter(|shown| shown.window == window)?;
        let outcome = shown.select.hear(input);
        shown.changed |= matches!(outcome, Outcome::Changed | Outcome::Pointer(_));
        Some((outcome, shown.stage.at))
    });
    let Some((outcome, at)) = outcome else { return };
    match outcome {
        // SAFETY: takes two numbers.
        Outcome::Pointer(to) => _ = unsafe { SetCursorPos(to.0 + at.0, to.1 + at.1) },
        Outcome::Take(area) => ENDED.set(Some(Some(Picked::Area(area)))),
        Outcome::Window(at) => ENDED.set(Some(Some(Picked::Window(at)))),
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
            // Something that was over it is gone.
            WM_PAINT => {
                let mut about = PAINTSTRUCT::default();
                let onto = BeginPaint(window, &mut about);
                let RECT { left, top, right, bottom } = about.rcPaint;
                SHOWN.with(|shown| {
                    if let Ok(shown) = shown.try_borrow()
                        && let Some(shown) = &*shown
                        && right > left
                        && bottom > top
                    {
                        let (width, height) = (right.abs_diff(left), bottom.abs_diff(top));
                        put(onto, &shown.paint.shown, Area { x: left, y: top, width, height });
                    }
                });
                EndPaint(window, &about);
            }
            WM_ERASEBKGND => return 1,
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(null_mut(), IDC_CROSS));
                return 1;
            }
            WM_MOUSEMOVE => {
                #[cfg(test)]
                super::measure::heard();
                hear(window, Input::Move(point(lparam)));
            }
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

/// Makes a window as large as `picture` at `at`, over all others and shown to nobody yet.
fn window(name: &str, procedure: WNDPROC, style: u32, at: (i32, i32), picture: &Picture) -> Result<HWND, String> {
    let name = wide(name);
    let (width, height) = (picture.width as i32, picture.height as i32);
    // SAFETY: the texts end in a zero and outlive their calls. A class that's there already only gives an error.
    unsafe {
        let program = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: procedure,
            hInstance: program,
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = style | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        let (none, own) = (null_mut(), name.as_ptr());
        let window = CreateWindowExW(style, own, own, WS_POPUP, at.0, at.1, width, height, none, none, program, null());
        if window.is_null() {
            return Err(format!("The selection didn't open: {}", std::io::Error::last_os_error()));
        }
        // Without Windows' own fade, which nobody can time.
        let still = 1_i32;
        DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED as u32, (&raw const still).cast(), 4);
        Ok(window)
    }
}

/// Puts a window over all others, without the keyboard.
fn on_top(window: HWND) {
    let as_it_is = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
    // SAFETY: a live window of this thread.
    unsafe { SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, as_it_is) };
}

// ── Public API ────────────────────────────
/// How the open selection ended, once it did: with something picked, or without.
pub fn ended() -> Option<Option<Picked>> {
    ENDED.take()
}

/// How long until something has to be shown; none while nothing changes.
pub fn due() -> Option<Duration> {
    let left = |last: Instant, frame: Duration| frame.saturating_sub(last.elapsed());
    let open = SHOWN.with_borrow(|shown| {
        let shown = shown.as_ref().filter(|shown| shown.changed || shown.comes.is_some())?;
        Some(left(shown.last, shown.stage.frame))
    });
    open.into_iter().chain(LEAVING.get().map(|leaving| left(leaving.last, leaving.frame))).min()
}

/// Shows what's due by now, and nothing else.
pub fn frame() {
    if due().is_none_or(|left| !left.is_zero()) {
        return;
    }
    SHOWN.with_borrow_mut(|shown| {
        if let Some(shown) = shown.as_mut().filter(|shown| shown.changed || shown.comes.is_some()) {
            shown.frame();
        }
    });
    if let Some(leaving) = LEAVING.get() {
        let left = 1.0 - eased(leaving.since.elapsed(), GOES);
        if left > 0.0 {
            solid(leaving.window, (left * f32::from(leaving.from)).round() as u8);
            LEAVING.set(Some(Leaving { last: Instant::now(), ..leaving }));
        } else {
            gone();
        }
    }
}

/// Whether the last selection is still fading away.
pub fn is_leaving() -> bool {
    LEAVING.get().is_some()
}

/// Takes away what's left of the last selection at once.
fn gone() {
    if let Some(leaving) = LEAVING.take() {
        // SAFETY: made by `Overlay::open` on this thread, and nobody else has it any more.
        unsafe { DestroyWindow(leaving.window) };
    }
}

/// The same before a screenshot, which it must not be on.
pub fn clear() {
    if is_leaving() {
        gone();
        // The screen still has it until its next picture.
        // SAFETY: takes nothing.
        unsafe { DwmFlush() };
    }
}

/// As when it opened, for another measurement.
#[cfg(test)]
pub fn start_over() {
    SHOWN.with_borrow_mut(|shown| {
        if let Some(shown) = shown {
            (shown.select.from, shown.changed) = (None, true);
        }
    });
}

impl Overlay {
    #[cfg(test)]
    pub fn window(&self) -> HWND {
        self.0
    }

    #[cfg(test)]
    pub fn under(&self) -> HWND {
        SHOWN.with_borrow(|shown| shown.as_ref().map_or(null_mut(), |shown| shown.under))
    }

    /// Shows the frozen screen and gives it the keyboard.
    pub fn open(paint: Paint, select: Select, stage: Stage) -> Result<Overlay, String> {
        gone();
        ENDED.set(None);
        let (at, fades, now) = (stage.at, stage.fades, Instant::now());
        // It never hears anything, so what the user does goes to what's under it.
        let deaf = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        let under = if fades { window(UNDER, Some(DefWindowProcW), deaf, at, paint.picture())? } else { null_mut() };
        let window = window(NAME, Some(procedure), 0, at, paint.picture()).inspect_err(|_| {
            // SAFETY: the window just made; null is nothing to take away.
            unsafe { DestroyWindow(under) };
        })?;
        let mut shown = Shown { paint, select, stage, window, under, comes: None, changed: false, last: now };
        shown.draw();
        if fades {
            solid(under, SOLID);
            on_top(under);
            fill(under, shown.paint.picture());
        }
        solid(window, if fades { 1 } else { SOLID });
        // SAFETY: the window made above.
        unsafe { ShowWindow(window, SW_SHOWNA) };
        on_top(window);
        fill(window, &shown.paint.shown);
        shown.comes = fades.then(Instant::now);
        SHOWN.set(Some(shown));
        #[cfg(test)]
        super::measure::opened();
        // SAFETY: as above.
        unsafe {
            if SetForegroundWindow(window) == 0 || GetForegroundWindow() != window {
                // Windows only lets the program that had the last input come forward. A hotkey is one; a start from a
                // command isn't, and this input that does nothing makes up for it.
                let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
                SendInput(1, &nothing, size_of::<INPUT>() as i32);
                SetForegroundWindow(window);
            }
        }
        Ok(Overlay(window))
    }

    /// Hands the picture as it was frozen to `look`.
    pub fn look<T>(&self, look: impl FnOnce(&Picture) -> T) -> Option<T> {
        SHOWN.with_borrow(|shown| shown.as_ref().map(|shown| look(shown.paint.picture())))
    }

    /// Ends the selection: the keyboard and the mouse are the user's again at once, and what's left fades away.
    pub fn close(self) {
        // Taking the window away says it's no longer active, which is nothing to hear any more: what it shows is gone
        // first.
        let Some(shown) = SHOWN.take() else { return };
        let Shown { paint, stage, under, comes, .. } = shown;
        if stage.fades {
            let (from, now) = (comes.map_or(SOLID, |since| risen(since.elapsed())), Instant::now());
            // It shows the same as the window it takes the place of, and only then takes it.
            solid(under, 0);
            on_top(under);
            fill(under, &paint.shown);
            solid(under, from);
            LEAVING.set(Some(Leaving { window: under, since: now, from, last: now, frame: stage.frame }));
        }
        // SAFETY: made in `open`, on this thread.
        unsafe { DestroyWindow(self.0) };
        ENDED.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_is_there_from_its_first_step_and_whole_at_its_end() {
        let steps: Vec<u8> = (0..=150).map(|ms| risen(Duration::from_millis(ms))).collect();
        assert!(steps[0] >= 1, "the mouse goes through a window that isn't there");
        assert!(steps.is_sorted() && steps[60] > 128 && steps[60] < SOLID);
        assert_eq!((steps[140], steps[150]), (SOLID, SOLID));
    }
}
