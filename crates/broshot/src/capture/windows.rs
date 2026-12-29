//! Windows: the windows on the desktop, those in front first, and which app each belongs to.

// ── Imports ───────────────────────────────
use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::mpsc::channel;
use std::time::Duration;

use broshot_core::{Area, Picture};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmFlush, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOTOWNER, GWL_EXSTYLE, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowDisplayAffinity,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, InternalGetWindowText, IsHungAppWindow, IsIconic,
    IsWindowVisible, PW_RENDERFULLCONTENT, SW_MINIMIZE, SetWindowDisplayAffinity, ShowWindowAsync,
    WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_TRANSPARENT,
};
use windows_sys::core::BOOL;

use super::screens;

// ── Constants ─────────────────────────────
/// The desktop itself: a click on it means the screen.
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];
/// The program that holds the windows of store apps, whose name says nothing.
const STORE_APPS: &str = "ApplicationFrameHost";
/// Smaller ones are helpers nobody means, in pixels.
const SMALLEST: u32 = 24;
/// How long a window takes to be gone from the screen: its effect, then Windows'.
const GONE: Duration = Duration::from_millis(600);
/// How long a window has to draw itself.
const PATIENCE: Duration = Duration::from_millis(700);

// ── Types ─────────────────────────────────
#[derive(Clone, Debug)]
pub struct Window {
    handle: usize,
    /// Without its shadow.
    pub area: Area,
}

/// What a screenshot of a window is called.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Named {
    pub app: String,
    pub title: String,
}

// ── Private helpers ───────────────────────
fn text(read: impl FnOnce(*mut u16, i32) -> i32) -> String {
    let mut wide = [0_u16; 512];
    let long = read(wide.as_mut_ptr(), wide.len() as i32);
    String::from_utf16_lossy(&wide[..usize::try_from(long).unwrap_or(0).min(wide.len())])
}

fn attribute<T: Default>(window: HWND, which: i32) -> Option<T> {
    let mut value = T::default();
    // SAFETY: `value` has the bytes it's said to have.
    let done = unsafe {
        DwmGetWindowAttribute(window, which as u32, (&raw mut value).cast::<c_void>(), size_of::<T>() as u32)
    };
    (done == 0).then_some(value)
}

/// Whether pictures of the screen have a window on them, as Windows counts it; 0 for one that's on them.
fn affinity(window: HWND) -> u32 {
    let mut affinity = WDA_NONE;
    // SAFETY: a local that outlives the call; a window that closed meanwhile only answers no.
    unsafe { GetWindowDisplayAffinity(window, &mut affinity) };
    affinity
}

/// Where a window is, when it's one a person sees.
fn seen(window: HWND) -> Option<Area> {
    // SAFETY: a window that closed meanwhile only answers no.
    unsafe {
        if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
            return None;
        }
        // Clicks go through it: a game's or a chat's overlay, over everything and mostly empty.
        if GetWindowLongPtrW(window, GWL_EXSTYLE) & WS_EX_TRANSPARENT as isize != 0 {
            return None;
        }
        // It's on no picture of the screen, as Broshot's own card.
        if affinity(window) == WDA_EXCLUDEFROMCAPTURE {
            return None;
        }
        // On another desktop, or a store app that sleeps.
        if attribute::<u32>(window, DWMWA_CLOAKED).unwrap_or(0) != 0 {
            return None;
        }
        let class = text(|out, room| GetClassNameW(window, out, room));
        if DESKTOP.contains(&class.as_str()) {
            return None;
        }
        let area = attribute::<RECT>(window, DWMWA_EXTENDED_FRAME_BOUNDS).or_else(|| {
            let mut area = RECT::default();
            (GetWindowRect(window, &mut area) != 0).then_some(area)
        })?;
        let area = Area {
            x: area.left,
            y: area.top,
            width: u32::try_from(area.right - area.left).ok()?,
            height: u32::try_from(area.bottom - area.top).ok()?,
        };
        (area.width >= SMALLEST && area.height >= SMALLEST).then_some(area)
    }
}

unsafe extern "system" fn each_window(window: HWND, list: LPARAM) -> BOOL {
    if let Some(area) = seen(window) {
        // SAFETY: `list` is the vector `all` passes, which outlives the call.
        let list = unsafe { &mut *std::ptr::with_exposed_provenance_mut::<Vec<Window>>(list as usize) };
        list.push(Window { handle: window.expose_provenance(), area });
    }
    1
}

unsafe extern "system" fn each_of_ours(window: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the vector `leave_us_out` passes, which outlives the call.
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        if id == GetCurrentProcessId() && IsWindowVisible(window) != 0 && affinity(window) == WDA_NONE {
            (*std::ptr::with_exposed_provenance_mut::<Vec<usize>>(list as usize)).push(window.expose_provenance());
        }
    }
    1
}

/// The program a window belongs to.
fn program(window: HWND) -> Option<String> {
    // SAFETY: the process is closed again, and the text has the room it's said to have.
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return None;
        }
        let (mut wide, mut long) = (vec![0_u16; 1024], 1024);
        let done = QueryFullProcessImageNameW(process, 0, wide.as_mut_ptr(), &mut long);
        CloseHandle(process);
        (done != 0).then(|| String::from_utf16_lossy(&wide[..long as usize]))
    }
}

/// The name a program gives itself: "Visual Studio Code" for `Code.exe`.
fn described(program: &str) -> Option<String> {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let path = wide(program);
    // SAFETY: every text ends in a zero, `about` has the room Windows asked for, and what it points into is `about`.
    unsafe {
        let long = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        let mut about = vec![0_u8; long as usize];
        if long == 0 || GetFileVersionInfoW(path.as_ptr(), 0, long, about.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let find = |name: &str| {
            let (mut value, mut size) = (null_mut::<c_void>(), 0);
            let found = VerQueryValueW(about.as_ptr().cast(), wide(name).as_ptr(), &mut value, &mut size);
            (found != 0 && size > 0 && !value.is_null()).then_some((value, size as usize))
        };
        let (languages, _) = find(r"\VarFileInfo\Translation")?;
        let [language, page] = languages.cast::<[u16; 2]>().read_unaligned();
        let (name, size) = find(&format!(r"\StringFileInfo\{language:04x}{page:04x}\FileDescription"))?;
        let name = std::slice::from_raw_parts(name.cast::<u16>(), size);
        let name = String::from_utf16_lossy(name).trim_end_matches('\0').trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

// ── Public API ────────────────────────────
/// Broshot's own windows, on no picture of the screen for as long as this is there.
pub struct LeftOut(Vec<usize>);

/// Leaves them out, so nobody has to wait until they're out of the way. Windows from before 2020 can't do that: there they
/// go, and come back as the app opens its window after the screenshot.
pub fn leave_us_out() -> LeftOut {
    let mut ours: Vec<usize> = Vec::new();
    let list = (&raw mut ours).expose_provenance() as LPARAM;
    // SAFETY: `each_of_ours` gets the list back, and only during this call. The windows are this program's.
    unsafe {
        EnumWindows(Some(each_of_ours), list);
        let mut all = true;
        for window in ours.iter().map(|window| std::ptr::with_exposed_provenance_mut(*window)) {
            if SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) == 0 {
                all = false;
                ShowWindowAsync(window, SW_MINIMIZE);
            }
        }
        if all {
            // The screen has them until its next picture, which may be on its way already.
            (0..2).for_each(|_| _ = DwmFlush());
        } else {
            std::thread::sleep(GONE);
        }
    }
    LeftOut(ours)
}

impl Drop for LeftOut {
    fn drop(&mut self) {
        for window in &self.0 {
            // SAFETY: as in `leave_us_out`.
            unsafe { SetWindowDisplayAffinity(std::ptr::with_exposed_provenance_mut(*window), WDA_NONE) };
        }
    }
}

/// Every window a person sees, the front one first.
pub fn all() -> Vec<Window> {
    let mut windows: Vec<Window> = Vec::new();
    let list = (&raw mut windows).expose_provenance() as LPARAM;
    // SAFETY: `each_window` gets the list back, and only during this call.
    unsafe { EnumWindows(Some(each_window), list) };
    windows
}

impl Window {
    fn handle(&self) -> HWND {
        std::ptr::with_exposed_provenance_mut(self.handle)
    }

    /// Whether this one was opened by `other`, as its menu or its dialog is.
    fn is_of(&self, other: &Window) -> bool {
        // SAFETY: a window that closed meanwhile has no owner.
        unsafe { GetAncestor(self.handle(), GA_ROOTOWNER) == other.handle() }
    }

    /// Has the window draw itself, without its shadow and as it is now. It has a moment for it: one that hangs would never
    /// answer.
    fn draw_itself(&self) -> Option<Picture> {
        let (window, area) = (self.clone(), self.area);
        let (tell, told) = channel();
        let draw = move || {
            #[cfg(test)]
            super::tests::hide();
            _ = tell.send(window.print());
        };
        std::thread::Builder::new().name("window picture".into()).spawn(draw).ok()?;
        told.recv_timeout(PATIENCE).ok().flatten().filter(|own| (own.width, own.height) == (area.width, area.height))
    }

    fn print(&self) -> Option<Picture> {
        let (window, mut around) = (self.handle(), RECT::default());
        // SAFETY: a local that outlives its call; a window that closed meanwhile only answers no.
        unsafe {
            if IsHungAppWindow(window) != 0 || GetWindowRect(window, &mut around) == 0 {
                return None;
            }
            // shortcut: Windows enlarges a program that knows nothing of scaling, and it draws itself small. Such a one is
            // taken from the screen; enlarge its picture here if that matters.
            let (mut dpi, mut same) = (96, 96);
            GetDpiForMonitor(
                MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
                MDT_EFFECTIVE_DPI,
                &mut dpi,
                &mut same,
            );
            if GetDpiForWindow(window) != dpi {
                return None;
            }
        }
        let (width, height) = (around.right.abs_diff(around.left), around.bottom.abs_diff(around.top));
        // SAFETY: a place to draw that's there during the call.
        let whole =
            screens::drawn(width, height, |_, onto| unsafe { PrintWindow(window, onto, PW_RENDERFULLCONTENT) != 0 })?;
        // Where it is now: it may have moved since the screen was taken.
        let frame = seen(window)?;
        let picture = whole.crop(Area { x: frame.x - around.left, y: frame.y - around.top, ..frame })?;
        // Some programs that draw with the graphics card leave it at that.
        let black = picture.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[..3] == [0; 3]);
        (!black).then_some(picture)
    }

    pub fn named(&self) -> Named {
        let window = self.handle();
        // Asks Windows, not the window, which may hang.
        // SAFETY: the text has the room it's said to have.
        let title = text(|out, room| unsafe { InternalGetWindowText(window, out, room) });
        let program = program(window).unwrap_or_default();
        let file = Path::new(&program).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let app = match file.as_str() {
            // Theirs is at the end of the title, after what's open: "Inbox - Mail".
            STORE_APPS => title.rsplit(" - ").next().unwrap_or_default().to_string(),
            _ => described(&program).unwrap_or(file),
        };
        Named { app, title }
    }
}

/// The window at `at` as it draws itself, when another one is over it on `frozen`, the desktop from `corner` on. None when it's
/// all to see there, and when it gives no picture of itself: then the one of the screen has to do.
pub fn uncovered(windows: &[Window], at: usize, frozen: &Picture, corner: (i32, i32)) -> Option<Picture> {
    let window = &windows[at];
    let over: Vec<&Window> = windows[..at].iter().filter(|other| other.area.within(window.area).is_some()).collect();
    // Its own menus and dialogs belong to it.
    let (own, others): (Vec<&Window>, Vec<&Window>) = over.into_iter().partition(|other| other.is_of(window));
    if others.is_empty() {
        return None;
    }
    let mut picture = window.draw_itself()?;
    for part in own.iter().rev().filter_map(|own| own.area.within(window.area)) {
        // shortcut: one that's half under another program's window is left out whole; give it a picture of its own if
        // somebody misses it.
        if others.iter().any(|other| other.area.within(part).is_some()) {
            continue;
        }
        let from = Area { x: part.x - corner.0, y: part.y - corner.1, ..part };
        picture.paste(frozen, from, (part.x - window.area.x, part.y - window.area.y));
    }
    Some(picture)
}

/// The app an area of the desktop mostly shows: the front window at its middle.
pub fn shown_in(windows: &[Window], area: Area) -> Named {
    let middle = (area.x + (area.width / 2) as i32, area.y + (area.height / 2) as i32);
    windows.iter().find(|window| window.area.contains(middle)).map(Window::named).unwrap_or_default()
}

/// The app that has all of a screen to itself: a game or a video.
pub fn filling(windows: &[Window], screen: Area) -> Named {
    // SAFETY: asks for a number.
    let front = unsafe { GetForegroundWindow() }.expose_provenance();
    let front = windows.iter().find(|window| window.handle == front && window.area.within(screen) == Some(screen));
    front.map(Window::named).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::ptr::null;
    use std::time::Instant;

    use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, RegisterClassW,
        WNDCLASSW, WS_POPUP, WS_VISIBLE,
    };

    use super::*;

    /// A window of one color, blue, green, red, on the hidden desktop.
    fn colored(name: &str, ([b, g, r], area): ([u8; 3], Area), owner: HWND) -> HWND {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: the name ends in a zero and outlives the calls.
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hbrBackground: CreateSolidBrush(u32::from_le_bytes([r, g, b, 0])),
                lpszClassName: name.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&class);
            let (style, none) = (WS_POPUP | WS_VISIBLE, null_mut());
            let Area { x, y, width, height } = area;
            let (width, height) = (width as i32, height as i32);
            let window =
                CreateWindowExW(0, name.as_ptr(), null(), style, x, y, width, height, owner, none, none, null());
            assert!(!window.is_null());
            window
        }
    }

    /// Runs `ask` on another thread, as the capture does, while this one's windows answer.
    fn answered<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> T {
        let ask = std::thread::spawn(|| {
            crate::capture::tests::hide();
            ask()
        });
        let mut message = MSG::default();
        while !ask.is_finished() {
            // SAFETY: messages of this thread's own windows.
            while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                unsafe { DispatchMessageW(&message) };
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        ask.join().unwrap()
    }

    #[test]
    fn a_covered_window_is_taken_without_what_covers_it() {
        const BACK: ([u8; 3], Area) = ([200, 120, 40], Area { x: 100, y: 100, width: 400, height: 300 });
        const MENU: ([u8; 3], Area) = ([90, 200, 90], Area { x: 120, y: 120, width: 60, height: 80 });
        const FRONT: ([u8; 3], Area) = ([30, 60, 220], Area { x: 300, y: 50, width: 400, height: 400 });
        let _turn = crate::capture::tests::turn();
        crate::capture::tests::hide();
        let back = colored("BroshotTestBack", BACK, null_mut());
        let menu = colored("BroshotTestMenu", MENU, back);
        let front = colored("BroshotTestFront", FRONT, null_mut());
        // Nobody draws the hidden desktop, so this is how it would be.
        let mut frozen = Picture::filled(800, 600, [9, 9, 9, 255]);
        for ([b, g, r], area) in [BACK, MENU, FRONT] {
            broshot_core::layers::fill(&mut frozen, area, [b, g, r, 255]);
        }
        let (taken, order) = answered(move || {
            let windows = all();
            let find = |area| windows.iter().position(|window| window.area == area).expect("it's there");
            let taken = [BACK, FRONT].map(|(_, area)| uncovered(&windows, find(area), &frozen, (0, 0)));
            (taken, windows)
        });
        // SAFETY: this thread's windows.
        [front, menu, back].into_iter().for_each(|window| _ = unsafe { DestroyWindow(window) });
        let got = taken.each_ref().map(Option::is_some);
        let [Some(taken), None] = taken else {
            panic!("only the one at the back is covered: {got:?}, front first {order:?}")
        };
        let color = |x, y| <[u8; 3]>::try_from(&taken.pixel(x, y)[..3]).unwrap();
        assert_eq!((taken.width, taken.height), (400, 300));
        assert_eq!((color(5, 5), color(350, 150)), (BACK.0, BACK.0), "in the open, and under the other one");
        assert_eq!(color(40, 40), MENU.0, "its own menu stays");
    }

    /// How right the pictures are that real windows draw of themselves, against what's on the screen. It tells only numbers:
    /// no picture and no name leaves this test. `cargo test -p broshot windows_draw_themselves -- --ignored --nocapture`
    #[test]
    #[ignore = "asks the real windows"]
    fn windows_draw_themselves() {
        let frozen = screens::freeze(false).unwrap();
        let windows = all();
        for (at, window) in windows.iter().enumerate() {
            let program = program(window.handle()).unwrap_or_default().to_lowercase();
            if ["unreal", "blender"].iter().any(|busy| program.contains(busy)) {
                println!("{at}: left alone");
                continue;
            }
            let (start, own) = (Instant::now(), window.draw_itself());
            let (took, Area { width, height, .. }) = (start.elapsed(), window.area);
            let Some(own) = own else {
                println!("{at}: {width}x{height}, no picture in {took:?}");
                continue;
            };
            let (mut same, mut seen) = (0_u32, 0_u32);
            for y in (0..height as i32).step_by(3) {
                for x in (0..width as i32).step_by(3) {
                    let on = (window.area.x + x, window.area.y + y);
                    let there = (on.0 - frozen.at.0, on.1 - frozen.at.1);
                    if windows[..at].iter().any(|other| other.area.contains(on))
                        || !frozen.picture.area().contains(there)
                    {
                        continue;
                    }
                    let (a, b) = (own.pixel(x as u32, y as u32), frozen.picture.pixel(there.0 as u32, there.1 as u32));
                    seen += 1;
                    same += u32::from((0..3).all(|at| a[at].abs_diff(b[at]) <= 8));
                }
            }
            let share = |part: u32, of: u32| 100 * part / of.max(1);
            println!(
                "{at}: {width}x{height}, {}% in the open, {}% of that the same, in {took:?}",
                share(seen * 9, width * height),
                share(same, seen)
            );
        }
    }

    #[test]
    fn a_program_says_its_name() {
        let folder = std::env::var("WINDIR").unwrap();
        let name = super::described(&format!(r"{folder}\explorer.exe"));
        assert!(name.is_some_and(|name| name.contains("Explorer") || !name.is_empty()));
        assert_eq!(super::described(r"C:\path\to\nothing.exe"), None);
    }
}
