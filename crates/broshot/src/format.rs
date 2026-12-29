//! Format: numbers, times and paths as people read them.

use std::path::Path;

use chrono::{DateTime, Local};

/// "1,234 screenshots", "1 screenshot".
pub fn count(many: usize, one: &str) -> String {
    let digits = many.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    format!("{text} {one}{}", if many == 1 { "" } else { "s" })
}

/// "15 Jun 2026, 14:05", here and now.
pub fn when(unix: i64) -> String {
    let at = DateTime::from_timestamp(unix, 0).unwrap_or_default().with_timezone(&Local);
    at.format("%-d %b %Y, %H:%M").to_string()
}

/// A path with Windows' own slashes, however it was put together.
pub fn path(path: &Path) -> String {
    path.display().to_string().replace('/', "\\")
}

/// The end of a path, which tells folders apart: "Pictures\Broshot".
pub fn short(folder: &Path) -> String {
    let names: Vec<_> = folder.iter().map(|name| name.to_string_lossy()).collect();
    path(Path::new(&names[names.len().saturating_sub(2)..].join("\\")))
}

/// "Area", "Area and Window", "Area, Window and Last area".
pub fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [before @ .., last] => format!("{} and {last}", before.join(", ")),
    }
}

pub fn bytes(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1_048_575 => format!("{} KB", bytes / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_easy_to_read() {
        assert_eq!(count(1, "screenshot"), "1 screenshot");
        assert_eq!(count(0, "screenshot"), "0 screenshots");
        assert_eq!(count(1_234_567, "file"), "1,234,567 files");
        assert_eq!(count(999, "file"), "999 files");
        assert_eq!((bytes(10), bytes(20_480), bytes(3_250_586)), ("10 B".into(), "20 KB".into(), "3.1 MB".into()));
    }
}
