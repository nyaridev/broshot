//! Engine: Cactus' library, loaded while the helper runs. It's built with MinGW, so it can't be linked into a program made
//! with Microsoft's tools; through its C functions it doesn't matter. `scripts/get-engine.py` pins its version.

// ── Imports ───────────────────────────────
use std::ffi::{CStr, CString, c_char, c_int};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use broshot_core::mirage::helper::Ask;
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

// ── Constants ─────────────────────────────
const LIBRARY: &str = "cactus.dll";
const MODEL: &str = "mirage.cact";
/// Room for an answer: 200 lines with their boxes take a tenth of it.
const ROOM: usize = 4 << 20;
/// The engine takes every core it finds. A few are nearly as fast (docs/adr/0003-reading-with-mirage.md), and leave the
/// rest to the user.
const THREADS: usize = 4;

// ── Types ─────────────────────────────────
type Load = unsafe extern "C" fn(*const u8, u64) -> c_int;
type LastError = unsafe extern "C" fn() -> *const c_char;
type SetThreads = unsafe extern "C" fn(c_int);
type Describe = unsafe extern "C" fn(
    *const u8,
    c_int,
    c_int,
    *const c_char,
    *const c_char,
    *const c_char,
    *mut c_char,
    c_int,
) -> c_int;

pub struct Engine {
    describe: Describe,
    last_error: LastError,
    out: Vec<u8>,
    /// The engine reads from it for as long as it runs.
    _model: Vec<u8>,
}

// ── Private helpers ───────────────────────
/// The library's function `name`, which the caller knows to have the type `F`.
unsafe fn function<F>(library: HMODULE, name: &CStr) -> Result<F, String> {
    // SAFETY: the library is never let go of, and `name` ends in a zero.
    let found = unsafe { GetProcAddress(library, name.as_ptr().cast()) };
    let found = found.ok_or_else(|| format!("{LIBRARY} has no {}", name.to_string_lossy()))?;
    const { assert!(size_of::<F>() == size_of::<unsafe extern "system" fn() -> isize>()) };
    // SAFETY: a function pointer as another of the same size; the caller vouches for its type.
    Ok(unsafe { std::mem::transmute_copy(&found) })
}

// ── Public API ────────────────────────────
impl Engine {
    /// Loads the library and the model from `folder`.
    pub fn load(folder: &Path) -> Result<Engine, String> {
        let path = std::path::absolute(folder.join(LIBRARY)).map_err(|error| error.to_string())?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let model = fs::read(folder.join(MODEL)).map_err(|error| format!("Can't read {MODEL}: {error}"))?;
        // SAFETY: the path ends in a zero. What the library itself needs is only looked for beside it and in Windows' own
        // folder. The types are those of `cactus.h` 4.2.2, and the model outlives the engine, which is never unloaded.
        unsafe {
            // A crash ends the helper without a message on the screen.
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
            let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
            let library = LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), flags);
            if library.is_null() {
                return Err(format!("Can't load {LIBRARY}: {}", std::io::Error::last_os_error()));
            }
            let load: Load = function(library, c"cactus_load")?;
            let set_threads: SetThreads = function(library, c"cactus_set_threads")?;
            let engine = Engine {
                describe: function(library, c"cactus_describe")?,
                last_error: function(library, c"cactus_last_error")?,
                out: vec![0; ROOM],
                _model: model,
            };
            let threads = std::thread::available_parallelism().map_or(1, usize::from).min(THREADS);
            set_threads(threads as c_int);
            if load(engine._model.as_ptr(), engine._model.len() as u64) < 0 {
                return Err(engine.error());
            }
            Ok(engine)
        }
    }

    fn error(&self) -> String {
        // SAFETY: the engine answers with a text of its own that ends in a zero, or null.
        let said = unsafe {
            let said = (self.last_error)();
            (!said.is_null()).then(|| CStr::from_ptr(said).to_string_lossy().into_owned())
        };
        format!("Mirage: {}", said.filter(|said| !said.is_empty()).unwrap_or_else(|| "it gave no reason".into()))
    }

    /// Asks Mirage about a picture; the answer is JSON.
    pub fn describe(&mut self, ask: &Ask) -> Result<Vec<u8>, String> {
        let options = CString::new(ask.options.as_str()).map_err(|error| error.to_string())?;
        let none = std::ptr::null();
        let (width, height) = (ask.width as c_int, ask.height as c_int);
        // SAFETY: `Ask::read` made sure the pixels fill the size, the options end in a zero, and `out` has the room it
        // says.
        let code = unsafe {
            let (out, room) = (self.out.as_mut_ptr().cast(), ROOM as c_int);
            (self.describe)(ask.rgb.as_ptr(), width, height, options.as_ptr(), none, none, out, room)
        };
        if code < 0 {
            return Err(self.error());
        }
        let end = self.out.iter().position(|byte| *byte == 0).unwrap_or(0);
        Ok(self.out[..end].to_vec())
    }
}
