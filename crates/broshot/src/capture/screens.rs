//! Screens: the monitors as they are, and a picture of all of them. Windows' own copy of the desktop is the fastest way
//! and right nearly always; an HDR screen would come out washed out that way and a game that has the screen to itself
//! black, so those are taken from the graphics card (`duplicate`).

// ── Imports ───────────────────────────────
use std::ffi::c_void;
use std::ptr::{null, null_mut};

use broshot_core::{Area, Picture, layers};
use windows_sys::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows_sys::Win32::Foundation::{LPARAM, LUID, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DEVMODEW, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GdiFlush, GetDC,
    GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetIconInfo, ICONINFO,
};
use windows_sys::core::BOOL;

use super::duplicate;

// ── Constants ─────────────────────────────
/// What a screen that doesn't say shows in a second.
const USUAL_RATE: u32 = 60;

// ── Types ─────────────────────────────────
/// A monitor on the desktop, in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub area: Area,
    /// 1 at 100%.
    pub scale: f32,
    /// How many pictures it shows in a second.
    pub rate: u32,
    /// As Windows names it: `\\.\DISPLAY1`.
    name: String,
    /// How bright white is on an HDR screen, 1 for 80 nits; none for an ordinary one.
    pub hdr: Option<f32>,
}

/// The desktop as it was at one moment. Its pixels are blue, green, red.
pub struct Frozen {
    pub picture: Picture,
    /// Where its top left is on the desktop.
    pub at: (i32, i32),
    /// Its screens, on the desktop.
    pub screens: Vec<Screen>,
}

// ── Private helpers ───────────────────────
fn name_of(wide: &[u16]) -> String {
    let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

/// Asks Windows about a display; `asked` begins with the header that says what.
fn display<T>(asked: &mut T) -> bool {
    // SAFETY: every structure this is called with begins with its header, whose size is that of the whole.
    unsafe { DisplayConfigGetDeviceInfo((asked as *mut T).cast()) == 0 }
}

fn header<T>(kind: i32, adapter: LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: size_of::<T>() as u32, adapterId: adapter, id }
}

/// The screens in HDR, by name, with how bright their white is.
fn hdr_screens() -> Vec<(String, f32)> {
    let (mut paths, mut modes) = (0, 0);
    // SAFETY: both counts are locals, then the lists have the room they say.
    let paths = unsafe {
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) != 0 {
            return Vec::new();
        }
        let mut path_list = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode_list = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        let (path_at, mode_at) = (path_list.as_mut_ptr(), mode_list.as_mut_ptr());
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, path_at, &mut modes, mode_at, null_mut()) != 0 {
            return Vec::new();
        }
        path_list.truncate(paths as usize);
        path_list
    };
    let hdr = paths.iter().filter_map(|path| {
        let (source, target) = (&path.sourceInfo, &path.targetInfo);
        let mut color = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
            header: header::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(
                DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                target.adapterId,
                target.id,
            ),
            ..Default::default()
        };
        // SAFETY: the bits are plain numbers whichever way they're read. The second says HDR is on.
        if !display(&mut color) || unsafe { color.Anonymous.value } & 2 == 0 {
            return None;
        }
        let kind = DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL;
        let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
            header: header::<DISPLAYCONFIG_SDR_WHITE_LEVEL>(kind, target.adapterId, target.id),
            SDRWhiteLevel: 0,
        };
        let level = if display(&mut white) && white.SDRWhiteLevel > 0 { white.SDRWhiteLevel } else { 1000 };
        let kind = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(kind, source.adapterId, source.id),
            ..Default::default()
        };
        display(&mut name).then(|| (name_of(&name.viewGdiDeviceName), level as f32 / 1000.0))
    });
    hdr.collect()
}

unsafe extern "system" fn each_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the vector `screens` passes, which outlives the call; `info` says its own size.
    unsafe {
        let list = &mut *std::ptr::with_exposed_provenance_mut::<Vec<Screen>>(list as usize);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, (&raw mut info).cast()) != 0 {
            let RECT { left, top, right, bottom } = info.monitorInfo.rcMonitor;
            let (mut dpi, mut same) = (96, 96);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            let known = EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0;
            // 0 and 1 stand for whatever the screen does by itself.
            let rate = if known && mode.dmDisplayFrequency > 1 { mode.dmDisplayFrequency } else { USUAL_RATE };
            let area = Area { x: left, y: top, width: right.abs_diff(left), height: bottom.abs_diff(top) };
            list.push(Screen { area, scale: dpi as f32 / 96.0, rate, name: name_of(&info.szDevice), hdr: None });
        }
    }
    1
}

/// The area all `screens` are in.
fn around(screens: &[Screen]) -> Area {
    let least = |side: fn(&Area) -> i32| screens.iter().map(|screen| side(&screen.area)).min().unwrap_or_default();
    let most = |side: fn(&Area) -> i32| screens.iter().map(|screen| side(&screen.area)).max().unwrap_or_default();
    let (x, y) = (least(|area| area.x), least(|area| area.y));
    Area { x, y, width: most(|area| area.right()).abs_diff(x), height: most(|area| area.bottom()).abs_diff(y) }
}

/// Draws the mouse pointer as it is now, if it shows.
fn draw_pointer(onto: HDC, desktop: Area) {
    let mut cursor = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: each structure is a local that outlives its call and says its size; the two bitmaps `GetIconInfo` makes are
    // this function's to delete.
    unsafe {
        if GetCursorInfo(&mut cursor) == 0 || cursor.flags & CURSOR_SHOWING == 0 {
            return;
        }
        let mut icon = ICONINFO::default();
        if GetIconInfo(cursor.hCursor, &mut icon) == 0 {
            return;
        }
        DeleteObject(icon.hbmMask);
        DeleteObject(icon.hbmColor);
        let x = cursor.ptScreenPos.x - icon.xHotspot as i32 - desktop.x;
        let y = cursor.ptScreenPos.y - icon.yHotspot as i32 - desktop.y;
        DrawIconEx(onto, x, y, cursor.hCursor, 0, 0, 0, null_mut(), DI_NORMAL);
    }
}

/// The description of `width` by `height` pixels of four bytes, from top to bottom.
pub fn layout(width: u32, height: u32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A picture that `draw` makes with Windows; none when it says that didn't work. It gets the pixels too, which are only
/// right after `GdiFlush`.
pub fn drawn(width: u32, height: u32, draw: impl FnOnce(&mut [u8], HDC) -> bool) -> Option<Picture> {
    let long = width as usize * height as usize * 4;
    if long == 0 {
        return None;
    }
    // SAFETY: the bitmap has `long` bytes, which `pixels` covers and which live until it's deleted; whatever is made here
    // is let go of here, on every way out.
    unsafe {
        let screen = GetDC(null_mut());
        let memory = CreateCompatibleDC(screen);
        let mut bits: *mut c_void = null_mut();
        let bitmap = CreateDIBSection(memory, &layout(width, height), DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut taken = None;
        if !bitmap.is_null() && !bits.is_null() {
            let before = SelectObject(memory, bitmap);
            let done = draw(std::slice::from_raw_parts_mut(bits.cast::<u8>(), long), memory);
            GdiFlush();
            taken = done.then(|| std::slice::from_raw_parts(bits.cast::<u8>(), long).to_vec());
            SelectObject(memory, before);
            DeleteObject(bitmap);
        }
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
        let mut rgba = taken?;
        // Windows leaves the fourth byte at whatever it was.
        rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = 255);
        Some(Picture::new(width, height, rgba))
    }
}

/// A copy of `desktop`, which `finish` may change before it's taken over.
fn copy(desktop: Area, finish: impl FnOnce(&mut [u8], HDC)) -> Result<Picture, String> {
    let (width, height) = (desktop.width as i32, desktop.height as i32);
    let picture = drawn(desktop.width, desktop.height, |pixels, memory| {
        // SAFETY: the screen's place to draw is given back.
        let done = unsafe {
            let screen = GetDC(null_mut());
            let done = BitBlt(memory, 0, 0, width, height, screen, desktop.x, desktop.y, SRCCOPY) != 0;
            ReleaseDC(null_mut(), screen);
            GdiFlush();
            done
        };
        if done {
            finish(pixels, memory);
        }
        done
    });
    picture.ok_or("Windows didn't give a picture of the screen.".into())
}

fn is_black(pixels: &[u8], desktop: Area, part: Area) -> bool {
    let stride = desktop.width as usize * 4;
    let (left, top) = ((part.x - desktop.x) as usize * 4, (part.y - desktop.y) as usize);
    // Every seventh row is plenty: anything on the screen is taller than that.
    let mut rows = (top..top + part.height as usize).step_by(7).map(|y| &pixels[y * stride + left..]);
    rows.all(|row| row[..part.width as usize * 4].as_chunks::<4>().0.iter().all(|pixel| pixel[..3] == [0; 3]))
}

// ── Public API ────────────────────────────
/// The monitors as they are now.
pub fn screens() -> Vec<Screen> {
    let mut screens: Vec<Screen> = Vec::new();
    let list = (&raw mut screens).expose_provenance() as LPARAM;
    // SAFETY: `each_monitor` gets the list back, and only during this call.
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(each_monitor), list) };
    for (name, white) in hdr_screens() {
        if let Some(screen) = screens.iter_mut().find(|screen| screen.name == name) {
            screen.hdr = Some(white);
        }
    }
    screens
}

/// The desktop now, with the mouse pointer on it when that's wanted.
pub fn freeze(pointer: bool) -> Result<Frozen, String> {
    let screens = screens();
    let desktop = around(&screens);
    let mut state = 0;
    // SAFETY: a local that outlives the call.
    let game = unsafe { SHQueryUserNotificationState(&mut state) } == 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN;
    let picture = copy(desktop, |pixels, memory| {
        for screen in &screens {
            // A black screen may be a game's, or really black: then the graphics card gives the same.
            if screen.hdr.is_none() && !game && !is_black(pixels, desktop, screen.area) {
                continue;
            }
            match duplicate::take(&screen.name, screen.hdr) {
                Ok(own) if (own.width, own.height) == (screen.area.width, screen.area.height) => {
                    let (stride, wide) = (desktop.width as usize * 4, own.width as usize * 4);
                    let left = (screen.area.x - desktop.x) as usize * 4;
                    let top = (screen.area.y - desktop.y) as usize;
                    for (y, row) in own.rgba.chunks_exact(wide).enumerate() {
                        pixels[(top + y) * stride + left..][..wide].copy_from_slice(row);
                    }
                }
                Ok(_) => {}
                // What Windows gave is there still.
                Err(why) => eprintln!("broshot: {} from the graphics card: {why}", screen.name),
            }
        }
        if pointer {
            draw_pointer(memory, desktop);
        }
    })?;
    Ok(Frozen { picture, at: (desktop.x, desktop.y), screens })
}

impl Frozen {
    /// A made-up desktop from a picture file, one screen at 100%, for tests: nothing of the real one is taken.
    pub fn pretend(picture: Picture) -> Frozen {
        let picture = layers::upright(picture);
        let screen = Screen { area: picture.area(), scale: 1.0, rate: USUAL_RATE, name: String::new(), hdr: None };
        Frozen { picture, at: (0, 0), screens: vec![screen] }
    }

    /// An area of the desktop as it is on the picture.
    pub fn inside(&self, area: Area) -> Area {
        Area { x: area.x - self.at.0, y: area.y - self.at.1, ..area }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_black_screen_is_told_from_one_beside_it() {
        let desktop = Area { x: -10, y: 0, width: 30, height: 20 };
        let mut pixels = vec![0; 30 * 20 * 4];
        let (left, right) = (Area { x: -10, y: 0, width: 10, height: 20 }, Area { x: 0, y: 0, width: 20, height: 20 });
        for y in 0..20 {
            pixels[(y * 30 + 25) * 4 + 1] = 9;
        }
        assert!(is_black(&pixels, desktop, left) && !is_black(&pixels, desktop, right));
    }

    /// Takes the real screens, and tells only numbers: no picture leaves this test.
    /// `cargo test --release -p broshot the_real_screens -- --ignored --nocapture`
    #[test]
    #[ignore = "takes the real screens"]
    fn the_real_screens() {
        let start = std::time::Instant::now();
        let list = screens();
        println!("{} screens found in {:?}", list.len(), start.elapsed());
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let frozen = freeze(true).unwrap();
            println!("{}x{} frozen in {:?}", frozen.picture.width, frozen.picture.height, start.elapsed());
        }
        let frozen = freeze(false).unwrap();
        for screen in &list {
            let start = std::time::Instant::now();
            let own = duplicate::take(&screen.name, screen.hdr);
            let took = start.elapsed();
            let part = frozen.picture.crop(frozen.inside(screen.area)).unwrap();
            let same = own.as_ref().map(|own| {
                let near = own.rgba.as_chunks::<4>().0.iter().zip(part.rgba.as_chunks::<4>().0);
                let near = near.filter(|(a, b)| (0..3).all(|channel| a[channel].abs_diff(b[channel]) <= 8)).count();
                100 * near / (part.rgba.len() / 4)
            });
            let (w, h) = (screen.area.width, screen.area.height);
            println!(
                "{w}x{h} at {}, HDR {:?}: the graphics card in {took:?}, {same:?}% the same",
                screen.scale, screen.hdr
            );
        }
    }
}
