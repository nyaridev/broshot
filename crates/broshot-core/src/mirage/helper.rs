//! Helper: runs Mirage's engine in a program of its own, `broshot-mirage.exe`. The engine is someone else's native code:
//! when it crashes only that program ends, and when it hangs it's ended; either way the next picture starts a new one.
//! Both ends of the talk between them are here.

// ── Imports ───────────────────────────────
use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

use super::Engine;

// ── Constants ─────────────────────────────
/// The longest one look at a picture may take. It takes about a second; a slow PC under load gets its time.
const PATIENCE: Duration = Duration::from_secs(60);
/// Nothing either end sends is larger, so a broken header can't ask for all the memory.
const LARGEST: usize = 512 << 20;

// ── Types ─────────────────────────────────
/// A look at some pixels, as the helper gets it.
#[derive(Debug, Default, PartialEq)]
pub struct Ask {
    pub width: u32,
    pub height: u32,
    pub options: String,
    pub rgb: Vec<u8>,
}

/// The engine, started when it's first asked something.
pub struct Helper {
    program: PathBuf,
    args: Vec<String>,
    patience: Duration,
    running: Option<Running>,
}

struct Running {
    child: Child,
    asks: Sender<Ask>,
    answers: Receiver<io::Result<Result<String, String>>>,
    _tied: Tied,
}

// ── The talk ──────────────────────────────
fn write_part(to: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let long = u32::try_from(bytes.len()).map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    to.write_all(&long.to_le_bytes())?;
    to.write_all(bytes)
}

fn read_number(from: &mut impl Read) -> io::Result<u32> {
    let mut number = [0; 4];
    from.read_exact(&mut number)?;
    Ok(u32::from_le_bytes(number))
}

fn read_part(from: &mut impl Read) -> io::Result<Vec<u8>> {
    let long = read_number(from)? as usize;
    if long > LARGEST {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; long];
    from.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_text(from: &mut impl Read) -> io::Result<String> {
    // The engine now and then cuts a letter of several bytes in half.
    Ok(String::from_utf8_lossy(&read_part(from)?).into_owned())
}

impl Ask {
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        to.write_all(&self.width.to_le_bytes())?;
        to.write_all(&self.height.to_le_bytes())?;
        write_part(to, self.options.as_bytes())?;
        write_part(to, &self.rgb)?;
        to.flush()
    }

    pub fn read(from: &mut impl Read) -> io::Result<Ask> {
        let (width, height) = (read_number(from)?, read_number(from)?);
        let ask = Ask { width, height, options: read_text(from)?, rgb: read_part(from)? };
        let right = u64::from(width) * u64::from(height) * 3 == ask.rgb.len() as u64;
        if right { Ok(ask) } else { Err(ErrorKind::InvalidData.into()) }
    }
}

pub fn write_answer(to: &mut impl Write, answer: Result<&[u8], &str>) -> io::Result<()> {
    to.write_all(&[u8::from(answer.is_ok())])?;
    write_part(to, answer.unwrap_or_else(str::as_bytes))?;
    to.flush()
}

fn read_answer(from: &mut impl Read) -> io::Result<Result<String, String>> {
    let mut fine = [0];
    from.read_exact(&mut fine)?;
    let text = read_text(from)?;
    Ok(if fine[0] == 1 { Ok(text) } else { Err(text) })
}

// ── A program that ends with this one ─────
#[cfg(windows)]
mod tied {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    /// Windows ends the helper once this is gone, also when Broshot itself crashes.
    pub struct Tied(HANDLE);

    // SAFETY: a job's handle belongs to the process and works on every thread.
    unsafe impl Send for Tied {}

    impl Tied {
        pub fn to(child: &Child) -> Tied {
            // SAFETY: `limits` is the structure this class of information takes and outlives the call; a job that couldn't
            // be made is null, which the calls after it only answer with an error.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let size = size_of_val(&limits) as u32;
                SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size);
                AssignProcessToJobObject(job, child.as_raw_handle());
                Tied(job)
            }
        }
    }

    impl Drop for Tied {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: made in `to`, and closed only here.
                unsafe { CloseHandle(self.0) };
            }
        }
    }
}
#[cfg(not(windows))]
mod tied {
    pub struct Tied;

    impl Tied {
        pub fn to(_: &std::process::Child) -> Tied {
            Tied
        }
    }
}
use tied::Tied;

// ── Running it ────────────────────────────
impl Running {
    fn start(program: &PathBuf, args: &[String]) -> io::Result<Running> {
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
            // Whatever the user does meanwhile comes first.
            command.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let tied = Tied::to(&child);
        let (mut to, from) = (child.stdin.take().expect("piped"), child.stdout.take().expect("piped"));
        let ((asks, asked), (answer, answers)) = (channel::<Ask>(), channel());
        // Both directions are on this thread: ending the helper is what frees it when the helper hangs.
        thread::Builder::new().name("mirage talk".into()).spawn(move || {
            let mut from = BufReader::new(from);
            for ask in asked {
                let said = ask.write(&mut to).and_then(|()| read_answer(&mut from));
                let over = said.is_err();
                if answer.send(said).is_err() || over {
                    return;
                }
            }
        })?;
        Ok(Running { child, asks, answers, _tied: tied })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Helper {
    /// The helper at `program`, which gets `args` when it starts.
    pub fn new(program: PathBuf, args: Vec<String>) -> Helper {
        Helper { program, args, patience: PATIENCE, running: None }
    }

    /// Lets go of the engine and its memory until it's asked again.
    pub fn rest(&mut self) {
        self.running = None;
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }
}

impl Engine for Helper {
    fn describe(&mut self, rgb: &[u8], width: u32, height: u32, options: &str) -> Result<String, String> {
        let running = match &mut self.running {
            Some(running) => running,
            none => {
                let started = Running::start(&self.program, &self.args);
                none.insert(started.map_err(|error| format!("Mirage didn't start: {error}"))?)
            }
        };
        let ask = Ask { width, height, options: options.into(), rgb: rgb.to_vec() };
        let _ = running.asks.send(ask);
        let why = match running.answers.recv_timeout(self.patience) {
            Ok(Ok(answer)) => return answer,
            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => "Mirage stopped while it was reading.",
            Err(RecvTimeoutError::Timeout) => "Mirage took too long.",
        };
        self.running = None;
        Err(why.into())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn what_one_end_writes_the_other_reads() {
        let ask = Ask { width: 2, height: 1, options: "{\"ż\":1}".into(), rgb: vec![1, 2, 3, 4, 5, 6] };
        let mut wire = Vec::new();
        ask.write(&mut wire).unwrap();
        assert_eq!(Ask::read(&mut &wire[..]).unwrap(), ask);
        assert!(Ask::read(&mut &wire[..wire.len() - 1]).is_err());
        wire[0] = 9;
        assert!(Ask::read(&mut &wire[..]).is_err(), "too few pixels for its size");
        let huge = [&[0; 8][..], &u32::MAX.to_le_bytes()].concat();
        assert_eq!(Ask::read(&mut &huge[..]).unwrap_err().kind(), ErrorKind::InvalidData);

        for answer in [Ok("{}"), Err("no model")] {
            let mut wire = Vec::new();
            write_answer(&mut wire, answer.map(str::as_bytes)).unwrap();
            assert_eq!(read_answer(&mut &wire[..]).unwrap(), answer.map(String::from).map_err(String::from));
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_crash_and_a_hang_are_errors_and_nothing_more() {
        let command = |line: &str| Helper::new("cmd.exe".into(), vec!["/c".into(), line.into()]);
        let mut crashed = command("exit 3");
        assert_eq!(crashed.describe(&[0; 3], 1, 1, "{}"), Err("Mirage stopped while it was reading.".into()));
        assert!(!crashed.is_running());

        // Reads nothing and says nothing; the picture is larger than what a pipe holds, so writing it hangs too.
        let mut hung = command("ping -n 30 127.0.0.1 >nul");
        hung.patience = Duration::from_millis(300);
        let start = Instant::now();
        assert_eq!(hung.describe(&vec![0; 3 << 20], 1024, 1024, "{}"), Err("Mirage took too long.".into()));
        assert!(start.elapsed() < Duration::from_secs(10) && !hung.is_running());

        let mut missing = Helper::new("C:/path/to/nothing.exe".into(), Vec::new());
        assert!(missing.describe(&[0; 3], 1, 1, "{}").unwrap_err().starts_with("Mirage didn't start"));
    }
}
