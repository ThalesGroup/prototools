// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Spec 0542 S1–S3: `FILE@START..END`, a byte range of a file, in the form
//! `protoscan --origin` prints (END exclusive). The bounds are decimal or
//! `0x` hexadecimal on input, and always decimal on output.

use std::fmt;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

/// `START..END`, END exclusive, START ≤ END.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

impl fmt::Display for ByteRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.start, self.end)
    }
}

/// A command-line input: a path, and the range of it to read, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangedPath {
    pub path: PathBuf,
    pub range: Option<ByteRange>,
}

impl fmt::Display for RangedPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.range {
            Some(r) => write!(f, "{}@{r}", self.path.display()),
            None => write!(f, "{}", self.path.display()),
        }
    }
}

/// Splits `arg` into a path and a range (S2). `exists` says whether a path
/// names an existing file, as the caller resolves paths (prototext's `-I`).
///
/// - `arg` naming an existing file is that file, whatever `@` it holds.
/// - Otherwise the last `@` splits it. When the part after the `@` is a
///   range, that is the result.
/// - When it is not a range, `arg` stays a plain path (the caller's `input
///   not found`), unless it contains `..` and the part before the `@`
///   exists: then it is a mistyped range, and the error says so. An open
///   end (`START..`) is refused the same way (spec 0542 N1).
pub fn split(arg: &str, exists: impl Fn(&Path) -> bool) -> Result<RangedPath, String> {
    let plain = || RangedPath {
        path: PathBuf::from(arg),
        range: None,
    };
    if exists(Path::new(arg)) {
        return Ok(plain());
    }
    let Some((path, text)) = arg.rsplit_once('@') else {
        return Ok(plain());
    };
    match parse(text) {
        Ok(range) => Ok(RangedPath {
            path: PathBuf::from(path),
            range: Some(range),
        }),
        Err(why) if text.contains("..") && exists(Path::new(path)) => Err(format!("{arg}: {why}")),
        Err(_) => Ok(plain()),
    }
}

/// `START..END`, each bound decimal or `0x` hexadecimal (S1).
pub fn parse(text: &str) -> Result<ByteRange, String> {
    let not_a_range = || format!("not a range: {text}");
    let (start, end) = text.split_once("..").ok_or_else(not_a_range)?;
    let start = bound(start).ok_or_else(not_a_range)?;
    if end.is_empty() {
        return Err(format!("open end: not supported yet: {text}"));
    }
    let end = bound(end).ok_or_else(not_a_range)?;
    if start > end {
        return Err(format!("START {start} is after END {end}"));
    }
    Ok(ByteRange { start, end })
}

fn bound(text: &str) -> Option<u64> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) => {
            u64::from_str_radix(hex, 16).ok()
        }
        Some(_) => None,
        None if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) => text.parse().ok(),
        None => None,
    }
}

impl ByteRange {
    /// Reads this range of `path`, and only it (S2, S3). The error names
    /// what failed, without the path, which the caller adds.
    pub fn read(&self, path: &Path) -> Result<Vec<u8>, String> {
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let size = file.metadata().map_err(|e| e.to_string())?.len();
        self.check(size)?;
        file.seek(SeekFrom::Start(self.start))
            .map_err(|e| e.to_string())?;
        let len = usize::try_from(self.end - self.start)
            .map_err(|_| format!("range {self} does not fit in memory"))?;
        let mut data = vec![0u8; len];
        file.read_exact(&mut data).map_err(|e| e.to_string())?;
        Ok(data)
    }

    /// END within a file of `size` bytes (S3).
    pub fn check(&self, size: u64) -> Result<(), String> {
        if self.end > size {
            return Err(format!(
                "END {} is past the end of the file ({size} bytes)",
                self.end
            ));
        }
        Ok(())
    }
}

/// Reads `input`: its range, or the whole file. The error names the input.
pub fn read(input: &RangedPath) -> Result<Vec<u8>, String> {
    match input.range {
        Some(range) => range.read(&input.path),
        None => std::fs::read(&input.path).map_err(|e| e.to_string()),
    }
    .map_err(|e| format!("{input}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(start: u64, end: u64) -> Option<ByteRange> {
        Some(ByteRange { start, end })
    }

    fn split_with(arg: &str, files: &[&str]) -> Result<RangedPath, String> {
        split(arg, |p| files.iter().any(|f| Path::new(f) == p))
    }

    /// Spec 0542 test plan 1.
    #[test]
    fn range_parses() {
        assert_eq!(parse("50..69"), Ok(ByteRange { start: 50, end: 69 }));
        assert_eq!(parse("0x32..0X45"), Ok(ByteRange { start: 50, end: 69 }));
        assert_eq!(parse("7..7"), Ok(ByteRange { start: 7, end: 7 }));
        for bad in ["50", "..69", "+5..9", "0x..9", "5..0xg", "5...9", "a..b"] {
            assert!(parse(bad).is_err(), "{bad} must not parse");
        }
        assert!(parse("50..").unwrap_err().starts_with("open end"));

        // The last `@` splits.
        let got = split_with("a@b.bin@50..69", &["a@b.bin"]).unwrap();
        assert_eq!(got.path, PathBuf::from("a@b.bin"));
        assert_eq!(got.range, r(50, 69));
        assert_eq!(got.to_string(), "a@b.bin@50..69");
        // A file named as written wins.
        let got = split_with("x@1..2", &["x@1..2"]).unwrap();
        assert_eq!((got.path, got.range), (PathBuf::from("x@1..2"), None));
        // Not a range, and no `..`: a plain path.
        let got = split_with("user@host.pb", &["user"]).unwrap();
        assert_eq!((got.path, got.range), (PathBuf::from("user@host.pb"), None));
        // A mistyped range on an existing file says so.
        assert_eq!(
            split_with("a.bin@50..9x", &["a.bin"]).unwrap_err(),
            "a.bin@50..9x: not a range: 50..9x"
        );
        assert!(split_with("a.bin@50..", &["a.bin"])
            .unwrap_err()
            .contains("open end"));
        // The same on a missing file: a plain path, the caller's not found.
        assert_eq!(split_with("b.bin@50..9x", &[]).unwrap().range, None);
    }

    /// Spec 0542 test plan 2.
    #[test]
    fn range_checks() {
        assert_eq!(parse("70..50").unwrap_err(), "START 70 is after END 50");
        let past = ByteRange {
            start: 50,
            end: 900,
        };
        assert_eq!(
            past.check(612).unwrap_err(),
            "END 900 is past the end of the file (612 bytes)"
        );
        assert!(ByteRange { start: 0, end: 612 }.check(612).is_ok());

        let dir = std::env::temp_dir().join(format!("prototools-range-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("blob");
        std::fs::write(&file, b"0123456789").unwrap();
        let input = |range| RangedPath {
            path: file.clone(),
            range,
        };
        assert_eq!(read(&input(r(2, 5))).unwrap(), b"234");
        assert_eq!(read(&input(None)).unwrap(), b"0123456789");
        let err = read(&input(r(2, 11))).unwrap_err();
        assert!(
            err.ends_with("@2..11: END 11 is past the end of the file (10 bytes)"),
            "{err}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
