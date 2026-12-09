// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Spec 0540 S4: the CLIs' stdout, whose reader may go (`… | head`).
//!
//! Rust ignores SIGPIPE, so a write to a pipe nobody reads fails with
//! `BrokenPipe`, which the CLIs used to report as an error, exit 1 — a
//! failed pipeline under `set -o pipefail`. Restoring SIGPIPE's default
//! would exit 141, failing it all the same. Here the process stops
//! quietly with exit 0: there is nobody left to tell.

use std::io::{self, StdoutLock, Write};

/// The locked stdout. A write or flush failing with `BrokenPipe` ends the
/// process with exit 0, printing nothing; any other error is returned.
pub struct Stdout(StdoutLock<'static>);

impl Stdout {
    pub fn lock() -> Self {
        Stdout(io::stdout().lock())
    }
}

impl Default for Stdout {
    fn default() -> Self {
        Self::lock()
    }
}

impl Write for Stdout {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf).map_err(closed)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush().map_err(closed)
    }
}

/// Exits 0 on `BrokenPipe`; any other error back to the caller.
fn closed(e: io::Error) -> io::Error {
    if e.kind() == io::ErrorKind::BrokenPipe {
        std::process::exit(0);
    }
    e
}

/// Ends the process after a write to stdout failed for a reason other
/// than a closed reader (a full disk, say): the error on stderr, exit 1
/// (spec 0553 C4, F31). A panic, exit 101, would read as a bug.
pub fn failed(e: &io::Error) -> ! {
    eprintln!("error: writing to standard output: {e}");
    std::process::exit(1);
}

/// Whether an output path names stdout: `-` (spec 0553 C3).
pub fn is_stdout(path: &std::path::Path) -> bool {
    path.as_os_str() == "-"
}

/// `print!` over [`Stdout`]. On an error other than a closed reader, the
/// error on stderr and exit 1 ([`failed`]).
#[macro_export]
macro_rules! out {
    ($($arg:tt)*) => {{
        use ::std::io::Write as _;
        if let Err(e) = write!($crate::stdout::Stdout::lock(), $($arg)*) {
            $crate::stdout::failed(&e);
        }
    }};
}

/// `println!` over [`Stdout`]. On an error other than a closed reader,
/// the error on stderr and exit 1 ([`failed`]).
#[macro_export]
macro_rules! outln {
    ($($arg:tt)*) => {{
        use ::std::io::Write as _;
        if let Err(e) = writeln!($crate::stdout::Stdout::lock(), $($arg)*) {
            $crate::stdout::failed(&e);
        }
    }};
}
