//! Clipboard: puts a screenshot and its text on Windows' clipboard, also while there's no window. The picture goes there
//! twice: as every program takes it, and as a PNG for those that know it.

// ── Imports ───────────────────────────────
use std::ptr::null_mut;
use std::time::Duration;

use broshot_core::Picture;
use broshot_core::picture::Format;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};

// ── Constants ─────────────────────────────
/// Another program may hold the clipboard for a moment.
const TRIES: usize = 20;
const RETRY: Duration = Duration::from_millis(25);

// ── Private helpers ───────────────────────
/// The picture as `CF_DIB` has it: a header, then the rows from the bottom up, each filled to four bytes. Without an alpha,
/// which some programs would take for see-through.
fn dib(picture: &Picture) -> Vec<u8> {
    let row = (picture.width as usize * 3).next_multiple_of(4);
    let size = row * picture.height as usize;
    let mut bytes = Vec::with_capacity(40 + size);
    bytes.extend(40_u32.to_le_bytes());
    bytes.extend(picture.width.to_le_bytes());
    bytes.extend(picture.height.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(24_u16.to_le_bytes());
    bytes.extend(0_u32.to_le_bytes());
    bytes.extend((size as u32).to_le_bytes());
    bytes.extend([0; 16]);
    for line in picture.rgba.chunks_exact(picture.width as usize * 4).rev() {
        bytes.extend(line.as_chunks::<4>().0.iter().flat_map(|[r, g, b, _]| [*b, *g, *r]));
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    bytes
}

fn text(words: &str) -> Vec<u8> {
    let words = words.replace("\r\n", "\n").replace('\n', "\r\n");
    words.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Hands `bytes` over; the clipboard has to be open and emptied by this thread.
fn put(format: u32, bytes: &[u8]) -> bool {
    // SAFETY: the memory is as large as `bytes`, locked while it's written, and Windows' own once it takes it.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if memory.is_null() {
            return false;
        }
        let at = GlobalLock(memory).cast::<u8>();
        if !at.is_null() {
            at.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            GlobalUnlock(memory);
            if !SetClipboardData(format, memory).is_null() {
                return true;
            }
        }
        GlobalFree(memory);
        false
    }
}

// ── Public API ────────────────────────────
/// Puts a picture, a text or both on the clipboard in place of what's there.
pub fn copy(picture: Option<&Picture>, words: Option<&str>) -> Result<(), String> {
    copy_packed(picture, || picture?.encode(Format::Png, 100).ok(), words)
}

/// `copy` for a picture that something else needs as a PNG too: `packed` gives that one.
pub fn copy_packed<P: AsRef<[u8]>>(
    picture: Option<&Picture>,
    packed: impl FnOnce() -> Option<P>,
    words: Option<&str>,
) -> Result<(), String> {
    // Everything is ready before the clipboard is taken, so nobody else waits for it long.
    let mut data = Vec::new();
    let mut packed_as = None;
    if let Some(picture) = picture {
        let png: Vec<u16> = "PNG\0".encode_utf16().collect();
        // SAFETY: the name ends in a zero.
        let png = unsafe { RegisterClipboardFormatW(png.as_ptr()) };
        data.push((u32::from(CF_DIB), dib(picture)));
        packed_as = packed().filter(|_| png != 0).map(|bytes| (png, bytes));
    }
    data.extend(words.map(|words| (u32::from(CF_UNICODETEXT), text(words))));
    let open = (0..TRIES).any(|round| {
        if round > 0 {
            std::thread::sleep(RETRY);
        }
        // SAFETY: closed again below, on this thread.
        unsafe { OpenClipboard(null_mut()) != 0 }
    });
    if !open {
        return Err("Another program is using the clipboard.".into());
    }
    // SAFETY: open since above.
    let done = unsafe {
        let emptied = EmptyClipboard() != 0;
        let packed = packed_as.iter().map(|(format, bytes)| (*format, bytes.as_ref()));
        let all = data.iter().map(|(format, bytes)| (*format, bytes.as_slice())).chain(packed);
        let done = emptied && all.fold(true, |all, (format, bytes)| put(format, bytes) && all);
        CloseClipboard();
        done
    };
    if done { Ok(()) } else { Err("Windows didn't take it.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The clipboard itself is the user's, so tests leave it alone.
    #[test]
    fn a_picture_is_upside_down_and_its_rows_are_filled() {
        let picture = Picture::new(1, 2, vec![1, 2, 3, 255, 4, 5, 6, 255]);
        let bytes = dib(&picture);
        assert_eq!(bytes.len(), 40 + 8);
        assert_eq!(bytes[40..], [6, 5, 4, 0, 3, 2, 1, 0]);
        assert_eq!((bytes[4], bytes[8], bytes[14]), (1, 2, 24));
    }

    #[test]
    fn a_text_has_the_line_ends_windows_uses() {
        let words: Vec<u16> = "a\r\nż\r\n\0".encode_utf16().collect();
        assert_eq!(text("a\nż\r\n"), words.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>());
    }
}
