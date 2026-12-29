//! Measure: how well the selection keeps up with the mouse, also when other programs have every core or the graphics card.
//! It's the real window on the tests' hidden desktop, with a mouse that moves 1000 times a second and, as Windows does it,
//! only ever has its newest place waiting.
//!
//! `cargo test --release -p broshot how_the_selection_keeps_up -- --ignored --nocapture`

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::HMODULE;
use ::windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use ::windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_FLAG, D3D11_QUERY_DESC, D3D11_QUERY_EVENT, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Query,
    ID3D11Texture2D,
};
use ::windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_LBUTTONDOWN, WM_MOUSEMOVE};

use super::overlay;
use super::paint::tests::desktop;
use super::select::Point;
use super::*;

/// How long each case is measured.
const LONG: Duration = Duration::from_millis(700);

// ── What the window tells ─────────────────
/// How many moves it heard, and each picture it showed: where its pointer was, and when it was there.
static HEARD: AtomicU64 = AtomicU64::new(0);
static SHOWN: Mutex<Vec<(Point, Instant)>> = Mutex::new(Vec::new());

pub fn heard() {
    HEARD.fetch_add(1, Ordering::SeqCst);
}

/// The whole selection is on the screen.
static OPENED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn opened() {
    *OPENED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
}

pub fn shown(pointer: Point) {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).push((pointer, Instant::now()));
}

// ── The mouse ─────────────────────────────
/// Where the mouse is after `step` thousandths of a second: over most of the picture, and never twice at one place soon.
fn place(step: u64, (width, height): (u32, u32)) -> Point {
    let turn = step as f64 / 1000.0 * std::f64::consts::TAU;
    let (x, y) = ((turn * 0.7).sin(), (turn * 1.1 + 0.6).sin());
    ((f64::from(width) * (0.5 + 0.42 * x)) as i32, (f64::from(height) * (0.5 + 0.42 * y)) as i32)
}

/// Moves the mouse over `window` for as long as a case takes, then wakes it once; gives when it was where.
fn moves(window: usize, size: (u32, u32), over: &AtomicBool) -> HashMap<Point, Instant> {
    // SAFETY: only this thread, which has to be on time while the cores are taken.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
    let window = std::ptr::with_exposed_provenance_mut(window);
    let (mut when, start, mut posted) = (HashMap::new(), Instant::now(), HEARD.load(Ordering::SeqCst));
    for step in 0.. {
        while start.elapsed() < Duration::from_millis(step) {
            std::hint::spin_loop();
        }
        if start.elapsed() > LONG {
            break;
        }
        let at = place(step, size);
        when.insert(at, Instant::now());
        if HEARD.load(Ordering::SeqCst) >= posted {
            posted += 1;
            // SAFETY: a window that's open for the whole case.
            unsafe { PostMessageW(window, WM_MOUSEMOVE, 0, (at.1 << 16 | at.0) as LPARAM) };
        }
    }
    over.store(true, Ordering::SeqCst);
    // SAFETY: as above; the message means nothing.
    unsafe { PostMessageW(window, WM_APP, 0, 0) };
    when
}

// ── What else the PC does ─────────────────
/// Work that goes on until it's dropped.
struct Load {
    on: Arc<AtomicBool>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Drop for Load {
    fn drop(&mut self) {
        self.on.store(false, Ordering::SeqCst);
        self.threads.drain(..).for_each(|thread| _ = thread.join());
    }
}

impl Load {
    fn start(threads: usize, work: impl Fn(&AtomicBool) + Clone + Send + 'static) -> Load {
        let on = Arc::new(AtomicBool::new(true));
        let one = |_| {
            let (on, work) = (on.clone(), work.clone());
            thread::spawn(move || work(&on))
        };
        let threads = (0..threads).map(one).collect();
        let load = Load { on, threads };
        thread::sleep(Duration::from_millis(250));
        load
    }

    /// Every core, as a render does.
    fn cores() -> Load {
        let cores = thread::available_parallelism().map_or(8, usize::from);
        Load::start(cores, |on| {
            while on.load(Ordering::Relaxed) {
                std::hint::spin_loop();
            }
        })
    }

    /// The graphics card, with large copies on it and nothing shown.
    fn card() -> Load {
        Load::start(1, |on| {
            let card = Card::new(4096);
            let batches = [(); 3].map(|()| card.query());
            for batch in 0_usize.. {
                let query = &batches[batch % batches.len()];
                if batch >= batches.len() {
                    card.wait(query);
                }
                if !on.load(Ordering::Relaxed) {
                    return;
                }
                (0..160).for_each(|_| card.copy());
                card.ends(query);
            }
        })
    }
}

/// The graphics card with two pictures on it.
struct Card {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pictures: [ID3D11Texture2D; 2],
    side: u32,
}

impl Card {
    fn new(side: u32) -> Card {
        let (mut device, mut context) = (None, None);
        let about = D3D11_TEXTURE2D_DESC {
            Width: side,
            Height: side,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        // SAFETY: every pointer is to a local that outlives its call.
        unsafe {
            let (flags, none) = (D3D11_CREATE_DEVICE_FLAG(0), HMODULE::default());
            let (own, way) = (Some(&raw mut device), Some(&raw mut context));
            let kind = D3D_DRIVER_TYPE_HARDWARE;
            D3D11CreateDevice(None, kind, none, flags, None, D3D11_SDK_VERSION, own, None, way).unwrap();
            let device: ID3D11Device = device.unwrap();
            let picture = || {
                let mut picture = None;
                device.CreateTexture2D(&about, None, Some(&mut picture)).unwrap();
                picture.unwrap()
            };
            Card { pictures: [picture(), picture()], device, context: context.unwrap(), side }
        }
    }

    fn query(&self) -> ID3D11Query {
        let mut query = None;
        let about = D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 };
        // SAFETY: as in `new`.
        unsafe { self.device.CreateQuery(&about, Some(&mut query)).unwrap() };
        query.unwrap()
    }

    fn copy(&self) {
        // SAFETY: two pictures of one size, on this device.
        unsafe { self.context.CopyResource(&self.pictures[0], &self.pictures[1]) };
    }

    fn ends(&self, query: &ID3D11Query) {
        // SAFETY: a query of this device.
        unsafe {
            self.context.End(query);
            self.context.Flush();
        }
    }

    fn wait(&self, query: &ID3D11Query) {
        let mut done = 0_i32;
        // SAFETY: the answer of such a query is a number of four bytes.
        while unsafe { self.context.GetData(query, Some((&raw mut done).cast()), 4, 0) }.is_err() || done == 0 {
            thread::sleep(Duration::from_micros(200));
        }
    }

    /// Puts a magnifier's worth of pixels on it, as a window drawn by the graphics card would, and waits for that.
    fn upload(&self, pixels: &[u8]) {
        let query = self.query();
        // SAFETY: the pixels fill the picture.
        unsafe { self.context.UpdateSubresource(&self.pictures[0], 0, None, pixels.as_ptr().cast(), self.side * 4, 0) };
        self.ends(&query);
        self.wait(&query);
    }
}

// ── The cases ─────────────────────────────
fn side_by_side(size: (u32, u32), first: u32) -> Vec<Area> {
    let left = Area { x: 0, y: 0, width: first, height: size.1 };
    let right = Area { x: first as i32, y: 0, width: size.0 - first, height: size.1 };
    [left, right].into_iter().filter(|screen| screen.width > 0).collect()
}

fn millis(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// Moves the mouse over the open selection, and says how it kept up.
fn case(name: &str, overlay: &Overlay, size: (u32, u32), drags: bool) {
    let window = overlay.window();
    overlay::start_over();
    if drags {
        // SAFETY: the open window of this thread.
        unsafe { PostMessageW(window, WM_LBUTTONDOWN, 1, ((size.1 as i32 / 2) << 16 | (size.0 as i32 / 2)) as LPARAM) };
    }
    SHOWN.lock().unwrap().clear();
    let (over, handle) = (AtomicBool::new(false), window.expose_provenance());
    let (mut worked, mut works, pace) = (Duration::ZERO, Vec::new(), Pace::new());
    let when = thread::scope(|scope| {
        let mouse = scope.spawn(|| moves(handle, size, &over));
        while !over.load(Ordering::SeqCst) {
            let work = turn(&pace);
            worked += work;
            works.push(work);
        }
        mouse.join().unwrap()
    });
    let shown = std::mem::take(&mut *SHOWN.lock().unwrap());
    let mut late: Vec<Duration> = shown.iter().filter_map(|(at, now)| Some(*now - *when.get(at)?)).collect();
    late.sort_unstable();
    let gap = shown.windows(2).map(|two| two[1].1 - two[0].1).max().unwrap_or(LONG);
    let middle = late.get(late.len() / 2).copied().unwrap_or(LONG);
    println!(
        "{name:28} {:4.0} shown/s, {:6.2} ms of work each ({:5.2} at most), move to shown {:6.2} ms ({:6.2} at most), longest gap {:6.1} ms",
        shown.len() as f64 / LONG.as_secs_f64(),
        millis(worked) / shown.len().max(1) as f64,
        millis(works.into_iter().max().unwrap_or_default()),
        millis(middle),
        millis(late.last().copied().unwrap_or(LONG)),
        millis(gap),
    );
}

/// Waits for what the thread has to do next and does it; gives how long that took, without the waiting.
fn turn(pace: &Pace) -> Duration {
    pace.wait(overlay::due());
    let start = Instant::now();
    // SAFETY: a message of this thread's queue.
    step(|message| _ = unsafe { DispatchMessageW(message) });
    start.elapsed()
}

/// Lets a fade run its way; gives how long it was still seen and the longest time between two of its steps.
fn fade(goes_on: impl Fn() -> bool) -> (Duration, Duration) {
    let (start, pace, mut last, mut gap) = (Instant::now(), Pace::new(), Instant::now(), Duration::ZERO);
    while goes_on() {
        turn(&pace);
        gap = gap.max(last.elapsed());
        last = Instant::now();
    }
    (start.elapsed(), gap)
}

#[test]
#[ignore = "measures"]
fn how_the_selection_keeps_up() {
    tests::hide();
    pace::hurry(true);
    let ink = Ink::new(true);
    for (name, size, first, scales) in [
        ("1080p", (1920, 1080), 1920, vec![1.0]),
        ("4K", (3840, 2160), 3840, vec![1.5]),
        ("two screens", (4480, 1440), 1920, vec![1.0, 1.0]),
    ] {
        let picture = desktop(size.0, size.1);
        let screens = side_by_side(size, first);
        let pointer = (size.0 as i32 / 2, size.1 as i32 / 2);
        let select = Select { windows_only: false, screens, windows: Vec::new(), pointer, from: None };
        let stage = |fades| Stage { scales: scales.clone(), at: (0, 0), frame: Duration::from_secs(1) / 165, fades };
        let open = || {
            let (picture, start) = (picture.clone(), Instant::now());
            let overlay = Overlay::open(Paint::new(picture, ink.clone()), select.clone(), stage(true)).unwrap();
            // Without giving it the keyboard: on a desktop nobody sees, Windows takes 2 seconds to refuse that.
            (overlay, OPENED.lock().unwrap().unwrap() - start)
        };
        for cores in [false, true] {
            let _load = cores.then(Load::cores);
            let (overlay, took) = open();
            let (comes, gap) = fade(|| overlay::due().is_some());
            let start = Instant::now();
            overlay.close();
            let closed = start.elapsed();
            let (goes, last_gap) = fade(overlay::is_leaving);
            println!(
                "{name}, cores {}: open in {:.1} ms, there after {:.0} ms (longest step {:.1}), closed in {:.1} ms, gone after {:.0} ms (longest step {:.1})",
                if cores { "taken" } else { "free" },
                millis(took),
                millis(comes),
                millis(gap),
                millis(closed),
                millis(goes),
                millis(last_gap),
            );
        }
        let (overlay, _) = open();
        type Loaded = fn() -> Option<Load>;
        let loads: [(&str, Loaded); 3] =
            [("idle", || None), ("cores taken", || Some(Load::cores())), ("card full", || Some(Load::card()))];
        for (load, start) in loads {
            let _load = start();
            case(&format!("{name}, {load}"), &overlay, size, false);
            case(&format!("{name}, {load}, drag"), &overlay, size, true);
        }
        overlay.close();
    }
}

/// What a full graphics card does to Windows itself, which puts every window on the screen, and to a program that draws
/// with the card. Nothing is shown and no window opened.
#[test]
#[ignore = "measures"]
fn what_a_full_graphics_card_holds_up() {
    let measure = |name: &str| {
        let mut frames: Vec<Duration> = Vec::new();
        let (card, pixels) = (Card::new(256), vec![90; 256 * 256 * 4]);
        let mut uploads: Vec<Duration> = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1500) {
            let now = Instant::now();
            // SAFETY: takes nothing.
            unsafe { DwmFlush() };
            frames.push(now.elapsed());
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1500) {
            let now = Instant::now();
            card.upload(&pixels);
            uploads.push(now.elapsed());
            thread::sleep(Duration::from_millis(5));
        }
        for (what, mut took) in [("Windows' frame", frames), ("drawn by the card", uploads)] {
            took.sort_unstable();
            let (middle, last) = (took[took.len() / 2], took[took.len() - 1]);
            println!("{name:12} {what:18} {:6.2} ms, {:6.2} at most", millis(middle), millis(last));
        }
    };
    // SAFETY: only this thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    measure("card idle");
    let _load = Load::card();
    measure("card full");
}
