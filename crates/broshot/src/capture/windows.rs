//! Windows: the windows on the desktop, those in front first, and which app each belongs to.

// ── Imports ───────────────────────────────
use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;
use std::time::Duration;

use broshot_core::Area;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmFlush, DwmGetWindowAttribute};
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindowDisplayAffinity, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, InternalGetWindowText, IsIconic, IsWindowVisible, SW_MINIMIZE,
    SetWindowDisplayAffinity, ShowWindowAsync, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_TRANSPARENT,
};
use windows_sys::core::BOOL;

// ── Constants ─────────────────────────────
/// The desktop itself: a click on it means the screen.
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];
/// The program that holds the windows of store apps, whose name says nothing.
const STORE_APPS: &str = "ApplicationFrameHost";
/// Smaller ones are helpers nobody means, in pixels.
const SMALLEST: u32 = 24;
/// How long a window takes to be gone from the screen: its effect, then Windows'.
const GONE: Duration = Duration::from_millis(600);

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
    pub fn named(&self) -> Named {
        let window: HWND = std::ptr::with_exposed_provenance_mut(self.handle);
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
    #[test]
    fn a_program_says_its_name() {
        let folder = std::env::var("WINDIR").unwrap();
        let name = super::described(&format!(r"{folder}\explorer.exe"));
        assert!(name.is_some_and(|name| name.contains("Explorer") || !name.is_empty()));
        assert_eq!(super::described(r"C:\path\to\nothing.exe"), None);
    }
}
