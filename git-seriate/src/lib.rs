// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Store undated snapshots of files in git, and rebuild one linear history
//! from them (specs 0450, 0452).
//!
//! A snapshot is a branch whose single, parentless commit holds the files
//! a source held, and a block saying where they come from. `settle` orders
//! the snapshots with the `seriation` crate and rebuilds the history from
//! them. What is specific to a kind of file comes through the traits of
//! [`plugins`].

pub mod archive;
pub mod backups;
pub mod cli;
pub mod combine;
pub mod commands;
pub mod compact;
pub mod format;
pub mod history;
pub mod layout;
pub mod lineage;
pub mod meet;
pub mod plugins;
mod sign;
pub mod store;

use std::fmt;

/// Why an operation failed.
#[derive(Debug)]
pub enum Error {
    /// Git refused, or the repository could not be read.
    Git(String),
    /// The operation would contradict what the repository holds.
    Refused(String),
    /// A check this crate makes on its own output failed.
    Bug(String),
    /// Reading files.
    Io(std::io::Error),
    /// `settle --verify-canon` found items a history commit's marker
    /// wrongly claims canonical (spec 0464 S4): their number, and the
    /// outcome, which names them, the history being written before the
    /// check (spec 0536 S6).
    NotCanonical {
        items: usize,
        outcome: Box<commands::SettleOutcome>,
    },
    /// A meeting with the histories refused snapshots (spec 0500 S2):
    /// `add`'s or `import`'s outcome, holding what was written before it,
    /// and the meeting, `meeting()` (spec 0537 S6).
    MeetingRefused(Box<commands::Refused>),
}

impl Error {
    pub(crate) fn git(e: impl fmt::Display) -> Self {
        Error::Git(e.to_string())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Git(m) => write!(f, "git: {m}"),
            Error::Refused(m) => f.write_str(m),
            Error::Bug(m) => write!(f, "internal error: {m}"),
            Error::Io(e) => write!(f, "{e}"),
            Error::MeetingRefused(r) => {
                f.write_str(r.meeting().refusal.as_deref().unwrap_or("refused"))
            }
            Error::NotCanonical { items, .. } => write!(
                f,
                "{items} item(s) of the history are not what their commit's canon_rules and \
                 renderer claim"
            ),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
