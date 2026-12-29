//! Keys: the hotkeys that work everywhere. Each is registered with Windows, which says when another app has it; then the
//! first free one of a few is offered. A new one is heard with a hook that only runs while Settings asks for it, as
//! Windows tells a window nothing of Print Screen.

// ── Imports ───────────────────────────────
use std::cell::RefCell;
use std::ptr::null_mut;

use broshot_core::settings::{Hotkeys, MOST_HOTKEYS};
use iro_ui::rune::Shortcut;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

// ── Constants ─────────────────────────────
/// What's offered in place of a key that's taken, for each capture in turn.
const SPARE: [&str; 12] = [
    "ctrl+shift+1",
    "ctrl+shift+2",
    "ctrl+shift+3",
    "ctrl+shift+4",
    "ctrl+alt+1",
    "ctrl+alt+2",
    "ctrl+alt+3",
    "ctrl+alt+4",
    "ctrl+shift+f9",
    "ctrl+shift+f10",
    "ctrl+shift+f11",
    "ctrl+shift+f12",
];
/// Keys with a name and a number of their own; letters, digits and F keys are counted.
const NAMED: [(&str, u32); 26] = [
    ("printscreen", 0x2C),
    ("space", 0x20),
    ("tab", 0x09),
    ("enter", 0x0D),
    ("backspace", 0x08),
    ("insert", 0x2D),
    ("delete", 0x2E),
    ("home", 0x24),
    ("end", 0x23),
    ("pageup", 0x21),
    ("pagedown", 0x22),
    ("left", 0x25),
    ("up", 0x26),
    ("right", 0x27),
    ("down", 0x28),
    ("semicolon", 0xBA),
    ("equal", 0xBB),
    ("comma", 0xBC),
    ("minus", 0xBD),
    ("period", 0xBE),
    ("slash", 0xBF),
    ("backquote", 0xC0),
    ("bracketleft", 0xDB),
    ("backslash", 0xDC),
    ("bracketright", 0xDD),
    ("quote", 0xDE),
];
const ESCAPE: u32 = 0x1B;
const BACKSPACE: u32 = 0x08;
const PRINT_SCREEN: u32 = 0x2C;
const TAB: u32 = 0x09;
const ENTER: u32 = 0x0D;
const SPACE: u32 = 0x20;
/// The number a key is tried under, away from the captures' own.
const TRY: i32 = 100;
/// Apps that take Print Screen, by program.
const OTHERS: [(&str, &str); 4] = [
    ("greenshot.exe", "Greenshot"),
    ("sharex.exe", "ShareX"),
    ("lightshot.exe", "Lightshot"),
    ("flameshot.exe", "Flameshot"),
];

// ── Types ─────────────────────────────────
/// The four captures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Area,
    Window,
    Screen,
    Again,
}

/// How it went with a hotkey.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Standing {
    #[default]
    Works,
    /// Another app has it: which one, when that's likely, and a free one to take instead.
    Taken { by: Option<&'static str>, free: Option<String> },
    /// Windows can't use it.
    Wrong,
}

/// How it went with each hotkey of each capture, in the order of `Kind::ALL`.
pub type Standings = [Vec<Standing>; 4];

/// What was pressed while a new hotkey was waited for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    Keys(String),
    /// Backspace: the hotkey goes.
    Clear,
    /// Escape: it stays as it was.
    Cancel,
}

// ── Private helpers ───────────────────────
/// A key's number in Windows, by its name.
fn number(name: &str) -> Option<u32> {
    if let Some((_, number)) = NAMED.iter().find(|(own, _)| *own == name) {
        return Some(*number);
    }
    let mut letters = name.chars();
    match (letters.next()?, letters.as_str()) {
        (c @ ('a'..='z' | '0'..='9'), "") => Some(u32::from(c.to_ascii_uppercase())),
        ('f', n) => n.parse().ok().filter(|n| (1..=24).contains(n)).map(|n: u32| 0x6F + n),
        _ => None,
    }
}

fn name(number: u32) -> Option<String> {
    if let Some((name, _)) = NAMED.iter().find(|(_, own)| *own == number) {
        return Some((*name).into());
    }
    match number {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(number).map(|c| c.to_ascii_lowercase().to_string()),
        0x70..=0x87 => Some(format!("f{}", number - 0x6F)),
        _ => None,
    }
}

/// The two numbers Windows registers a hotkey by.
fn numbers(hotkey: &str) -> Option<(u32, u32)> {
    let shortcut: Shortcut = hotkey.parse().ok()?;
    shortcut.require_modifier().ok()?;
    let held = shortcut.modifiers();
    let mods = [(held.ctrl, MOD_CONTROL), (held.alt, MOD_ALT), (held.shift, MOD_SHIFT), (held.logo, MOD_WIN)];
    let mods = mods.into_iter().filter(|(on, _)| *on).fold(MOD_NOREPEAT, |all, (_, one)| all | one);
    let text = shortcut.to_string();
    Some((mods, number(text.rsplit('+').next()?)?))
}

/// Registers a hotkey for this thread; false when another app has it.
fn register(id: i32, (mods, key): (u32, u32)) -> bool {
    // SAFETY: without a window the thread itself gets the message.
    unsafe { RegisterHotKey(null_mut(), id, mods, key) != 0 }
}

fn unregister(id: i32) {
    // SAFETY: one that isn't registered only answers no.
    unsafe { UnregisterHotKey(null_mut(), id) };
}

/// The app that most likely has a taken key.
fn taker() -> Option<&'static str> {
    // SAFETY: the list is closed again, and `one` says its size.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let (mut there, mut found) = (Process32FirstW(list, &mut one), None);
        while there != 0 && found.is_none() {
            let end = one.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let program = String::from_utf16_lossy(&one.szExeFile[..end]).to_lowercase();
            found = OTHERS.iter().find(|(own, _)| *own == program).map(|(_, name)| *name);
            there = Process32NextW(list, &mut one);
        }
        CloseHandle(list);
        found
    }
}

// ── Public API ────────────────────────────
impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Area, Kind::Window, Kind::Screen, Kind::Again];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Area => "Area",
            Kind::Window => "Window",
            Kind::Screen => "Full screen",
            Kind::Again => "Last area",
        }
    }

    /// As it's written in a command.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Area => "area",
            Kind::Window => "window",
            Kind::Screen => "screen",
            Kind::Again => "again",
        }
    }

    /// The hotkeys of this capture.
    pub fn of(self, hotkeys: &Hotkeys) -> &[String] {
        match self {
            Kind::Area => &hotkeys.area,
            Kind::Window => &hotkeys.window,
            Kind::Screen => &hotkeys.screen,
            Kind::Again => &hotkeys.again,
        }
    }

    pub fn of_mut(self, hotkeys: &mut Hotkeys) -> &mut Vec<String> {
        match self {
            Kind::Area => &mut hotkeys.area,
            Kind::Window => &mut hotkeys.window,
            Kind::Screen => &mut hotkeys.screen,
            Kind::Again => &mut hotkeys.again,
        }
    }

    /// The number the hotkey at `at` of this capture is registered under.
    fn id(self, at: usize) -> i32 {
        (self as usize * MOST_HOTKEYS + at + 1) as i32
    }

    /// The capture whose hotkey was pressed, by the number it's registered under.
    pub fn pressed(id: usize) -> Option<Kind> {
        Kind::ALL.get(id.checked_sub(1)? / MOST_HOTKEYS).copied()
    }
}

/// The keycaps of a hotkey: "Ctrl", "Shift", "4".
pub fn caps(hotkey: &str) -> Vec<String> {
    let caps = hotkey.parse::<Shortcut>().map(|shortcut| shortcut.menu_keycaps()).unwrap_or_default();
    // Rune writes it as one word or shortened, by platform.
    caps.into_iter().map(|cap| if cap.to_lowercase().starts_with("pr") { "Print Screen".into() } else { cap }).collect()
}

/// Lets go of every hotkey.
pub fn release() {
    (1..Kind::Again.id(MOST_HOTKEYS)).for_each(unregister);
}

/// Registers the hotkeys in place of those before, for this thread; says how it went with each.
pub fn apply(hotkeys: &Hotkeys) -> Standings {
    release();
    let mut standings = Kind::ALL.map(|kind| {
        let each = kind.of(hotkeys).iter().take(MOST_HOTKEYS).enumerate();
        each.map(|(at, hotkey)| match numbers(hotkey) {
            None => Standing::Wrong,
            Some(numbers) if register(kind.id(at), numbers) => Standing::Works,
            Some(_) => Standing::Taken { by: None, free: None },
        })
        .collect::<Vec<_>>()
    });
    if standings.iter().flatten().any(|one| matches!(one, Standing::Taken { .. })) {
        let taker = taker();
        let used: Vec<&String> = Kind::ALL.iter().flat_map(|kind| kind.of(hotkeys)).collect();
        let mut spare = SPARE.iter().filter(|key| !used.iter().any(|used| used == *key)).filter(|key| {
            let free = numbers(key).is_some_and(|numbers| register(TRY, numbers));
            unregister(TRY);
            free
        });
        for one in standings.iter_mut().flatten() {
            if let Standing::Taken { by, free } = one {
                (*by, *free) = (taker, spare.next().map(ToString::to_string));
            }
        }
    }
    standings
}

// ── Hearing a new one ─────────────────────
type Tell = Box<dyn Fn(Heard)>;

thread_local! {
    static TELL: RefCell<Option<Tell>> = const { RefCell::new(None) };
}

/// Hears the keys while it lives. All that could be a hotkey reach nobody else meanwhile.
pub struct Listener(HHOOK);

/// Never in a test, where it would be the keyboard someone works at meanwhile.
fn is_down(key: u16) -> bool {
    // SAFETY: asks for a number.
    !cfg!(test) && unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

/// What a key does while a new hotkey is waited for, with the held keys as they're written (`ctrl+`); none for one that
/// can't be part of a hotkey.
fn meaning(key: u32, held: &str) -> Option<Heard> {
    match key {
        ESCAPE => Some(Heard::Cancel),
        BACKSPACE if held.is_empty() => Some(Heard::Clear),
        _ => Some(Heard::Keys(held.to_string() + &name(key)?)),
    }
}

/// Whether this message is the press that counts. Windows says nothing of Print Screen but that it was let go.
fn counts(key: u32, message: u32) -> bool {
    let released = key == PRINT_SCREEN && matches!(message, WM_KEYUP | WM_SYSKEYUP);
    released || matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN)
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: with HC_ACTION `lparam` is the structure Windows documents, for the length of the call.
    unsafe {
        if code != HC_ACTION as i32 {
            return CallNextHookEx(null_mut(), code, wparam, lparam);
        }
        let key = (*std::ptr::with_exposed_provenance::<KBDLLHOOKSTRUCT>(lparam as usize)).vkCode;
        let held = [
            (is_down(VK_CONTROL), "ctrl+"),
            (is_down(VK_MENU), "alt+"),
            (is_down(VK_SHIFT), "shift+"),
            (is_down(VK_LWIN) || is_down(VK_RWIN), "super+"),
        ];
        let held: String = held.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
        // Ctrl and the others go on, or Windows would think they're still held; so does a key that can't be used.
        let Some(heard) = meaning(key, &held) else { return CallNextHookEx(null_mut(), code, wparam, lparam) };
        let usable = !matches!(&heard, Heard::Keys(hotkey) if numbers(hotkey).is_none());
        // They can't be hotkeys and get around the window: to "Add another", say. Held since before, as the key that made
        // this listen may be, they'd press again and again.
        let press = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if !usable && matches!(key, TAB | ENTER | SPACE) && !(press && is_down(key as u16)) {
            return CallNextHookEx(null_mut(), code, wparam, lparam);
        }
        if usable && counts(key, wparam as u32) {
            TELL.with_borrow(|tell| tell.iter().for_each(|tell| tell(heard.clone())));
        }
        1
    }
}

impl Listener {
    /// Hears keys on this thread, which has to take its messages meanwhile.
    pub fn start(tell: impl Fn(Heard) + 'static) -> Option<Listener> {
        TELL.set(Some(Box::new(tell)));
        // SAFETY: `hook` has the type this kind asks for and is part of this program.
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0) };
        (!hook.is_null()).then_some(Listener(hook))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: set in `start`, on this thread.
        unsafe { UnhookWindowsHookEx(self.0) };
        TELL.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_have_their_numbers() {
        assert_eq!(numbers("printscreen"), Some((MOD_NOREPEAT, 0x2C)));
        assert_eq!(numbers("ctrl+shift+4"), Some((MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT, 0x34)));
        assert_eq!(numbers("alt+f12"), Some((MOD_NOREPEAT | MOD_ALT, 0x7B)));
        assert_eq!(numbers("a"), None, "it would take the letter from every app");
        assert_eq!(numbers("shift+a"), None);
        assert_eq!(numbers("nonsense"), None);
        for key in (0..=0xFE).filter_map(name) {
            assert_eq!(number(&key).and_then(name), Some(key));
        }
        assert!(SPARE.iter().all(|key| numbers(key).is_some()));
    }

    #[test]
    fn keycaps_are_words_people_know() {
        assert_eq!(caps("ctrl+shift+4"), ["Ctrl", "Shift", "4"]);
        assert_eq!(caps("alt+printscreen"), ["Alt", "Print Screen"]);
    }

    /// Takes keys nobody uses, for a moment and only while the test runs.
    #[test]
    fn a_taken_hotkey_says_so_and_offers_another() {
        let (own, other) = ("ctrl+alt+shift+f23", "ctrl+alt+shift+f24");
        let holder = std::thread::spawn({
            let (ready, wait) = std::sync::mpsc::channel::<()>();
            let (tell, told) = std::sync::mpsc::channel();
            let holder = move || {
                tell.send(register(TRY + 1, numbers(own).unwrap())).unwrap();
                let _ = wait.recv();
                unregister(TRY + 1);
            };
            let thread = std::thread::spawn(holder);
            assert!(told.recv().unwrap(), "nobody else has it");
            move || {
                let hotkeys = Hotkeys {
                    area: vec![own.into(), other.into()],
                    window: Vec::new(),
                    screen: vec!["x".into()],
                    again: Vec::new(),
                };
                let standing = apply(&hotkeys);
                release();
                drop(ready);
                thread.join().unwrap();
                standing
            }
        });
        let standing = holder.join().unwrap();
        let [Standing::Taken { free, .. }, Standing::Works] = &standing[0][..] else { panic!("{standing:?}") };
        assert!(free.as_ref().is_some_and(|free| SPARE.contains(&free.as_str())));
        assert_eq!(standing[1..], [vec![], vec![Standing::Wrong], vec![]]);
    }

    #[test]
    fn every_hotkey_takes_its_own_capture() {
        for kind in Kind::ALL {
            for at in 0..MOST_HOTKEYS {
                assert_eq!(Kind::pressed(kind.id(at) as usize), Some(kind));
            }
        }
        assert_eq!((Kind::pressed(0), Kind::pressed(TRY as usize)), (None, None));
    }

    /// Windows tells nobody that Print Screen went down, so what the hook hears is that it came up.
    #[test]
    fn print_screen_is_heard_when_its_let_go() {
        let heard = std::rc::Rc::new(RefCell::new(Vec::new()));
        let own = heard.clone();
        TELL.set(Some(Box::new(move |one| own.borrow_mut().push(one))));
        let send = |key: u32, message: u32| {
            let key = KBDLLHOOKSTRUCT { vkCode: key, ..Default::default() };
            let at = (&raw const key).expose_provenance() as LPARAM;
            // SAFETY: `key` is what the hook reads, and outlives the call.
            unsafe { hook(HC_ACTION as i32, message as WPARAM, at) }
        };
        assert_eq!(send(PRINT_SCREEN, WM_KEYUP), 1, "nobody else gets it");
        assert_eq!(send(0x41, WM_KEYDOWN), 1, "nor this one, which can't be a hotkey");
        assert_eq!(send(TAB, WM_KEYDOWN), 0, "it moves on to the buttons");
        send(0x78, WM_KEYDOWN);
        send(0x78, WM_KEYUP);
        send(BACKSPACE, WM_KEYDOWN);
        send(ESCAPE, WM_KEYDOWN);
        TELL.set(None);
        let keys = |keys: &str| Heard::Keys(keys.into());
        // A letter alone would be taken from every app.
        assert_eq!(*heard.borrow(), [keys("printscreen"), keys("f9"), Heard::Clear, Heard::Cancel]);
        assert_eq!(meaning(PRINT_SCREEN, "ctrl+shift+"), Some(keys("ctrl+shift+printscreen")));
        assert_eq!(meaning(BACKSPACE, "ctrl+"), Some(keys("ctrl+backspace")));
        assert_eq!(meaning(u32::from(VK_CONTROL), "ctrl+"), None);
    }
}
