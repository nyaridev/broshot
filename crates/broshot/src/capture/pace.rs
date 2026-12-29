//! Pace: when the capture thread wakes and how soon it gets a turn. While a selection is open it goes before other
//! programs, which may have every core for a render or a build, and what Broshot does itself stands back.

// ── Imports ───────────────────────────────
use std::cell::Cell;
use std::ptr::null;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, GetCurrentThread, INFINITE, SetThreadPriority,
    SetWaitableTimer, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_TIME_CRITICAL,
    TIMER_ALL_ACCESS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, QS_ALLINPUT};

// ── State ─────────────────────────────────
static HURRIES: AtomicBool = AtomicBool::new(false);

thread_local! {
    static FIRST: Cell<bool> = const { Cell::new(false) };
}

/// Windows' ordinary timers are up to 16 ms late, a whole frame; this one isn't. Null where Windows has none such.
pub struct Pace(HANDLE);

// ── Private helpers ───────────────────────
fn priority(of: i32) {
    // SAFETY: this thread's own handle, which needs no closing.
    unsafe { SetThreadPriority(GetCurrentThread(), of) };
}

// ── Public API ────────────────────────────
/// Whether a screenshot is being selected, for the capture thread to say. It has its turn first as long as one is.
pub fn hurry(on: bool) {
    if FIRST.replace(on) != on {
        priority(if on { THREAD_PRIORITY_TIME_CRITICAL } else { THREAD_PRIORITY_NORMAL });
        HURRIES.store(on, Ordering::Relaxed);
    }
}

/// Waits while a screenshot is being selected, for work that nobody waits for.
pub fn stand_back() {
    while HURRIES.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Does `work` on this thread after everything else that has something to do.
pub fn last<T>(work: impl FnOnce() -> T) -> T {
    /// Also when `work` crashes: the thread goes on with something else.
    struct Again;
    impl Drop for Again {
        fn drop(&mut self) {
            priority(THREAD_PRIORITY_NORMAL);
        }
    }
    priority(THREAD_PRIORITY_BELOW_NORMAL);
    let _again = Again;
    work()
}

impl Pace {
    pub fn new() -> Pace {
        // SAFETY: a timer without a name, closed when this goes.
        Pace(unsafe { CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS) })
    }

    /// Waits for a message, and for `most` when that's said.
    pub fn wait(&self, most: Option<Duration>) {
        // Counted in tenths of a microsecond, from now on when it's negative.
        let due = most.map(|most| -((most.as_nanos() / 100) as i64));
        if due == Some(0) {
            return;
        }
        // SAFETY: `due` is a local that outlives its call, and the timer is open as long as this is.
        unsafe {
            let set =
                due.is_some_and(|due| !self.0.is_null() && SetWaitableTimer(self.0, &due, 0, None, null(), 0) != 0);
            let spare = if set { INFINITE } else { most.map_or(INFINITE, |most| most.as_millis() as u32 + 1) };
            MsgWaitForMultipleObjectsEx(u32::from(set), &self.0, spare, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
}

impl Drop for Pace {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: made in `new`, and closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }
}
