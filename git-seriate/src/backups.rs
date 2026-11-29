// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! A history's backups (spec 0505): before an operation moves or deletes
//! any of its lineage branches, every lineage's tip as the operation found
//! it is saved under `refs/seriate/backups/<history>/<N>/<lineage>`, one
//! set per operation, `N` one more than the highest the history uses.

use std::cell::Cell;
use std::collections::BTreeMap;

use gix::refs::transaction::PreviousValue;
use gix::ObjectId;

use crate::history::History;
use crate::layout::{full_name, BACKUPS};
use crate::store;
use crate::Error;

/// One operation's set, numbered when the operation starts and written the
/// first time a lineage branch is about to move.
pub struct Backups {
    history: String,
    n: u64,
    /// Every lineage's tip as the operation found it (S3).
    tips: BTreeMap<String, ObjectId>,
    dry_run: bool,
    taken: Cell<bool>,
}

/// A set an operation wrote, or would write with `dry_run`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    /// `refs/seriate/backups/<history>/<N>`.
    pub set: String,
    /// Its lineages, in name order.
    pub lineages: Vec<String>,
}

impl Backups {
    /// The set of `history` as read now, numbered (S2): one more than the
    /// highest decimal component under the history's backups, 1 when there
    /// is none; any other component ignored.
    pub fn new(repo: &gix::Repository, history: &History, dry_run: bool) -> Result<Self, Error> {
        let prefix = format!("{BACKUPS}{}/", history.name);
        let mut highest = 0;
        for (rest, _) in store::refs_under(repo, &prefix)? {
            let Some((n, _)) = rest.split_once('/') else {
                continue;
            };
            if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(n) = n.parse::<u64>() {
                    highest = highest.max(n);
                }
            }
        }
        Ok(Self {
            history: history.name.clone(),
            n: highest + 1,
            tips: history.tips.clone(),
            dry_run,
            taken: Cell::new(false),
        })
    }

    fn set(&self) -> String {
        format!("{BACKUPS}{}/{}", self.history, self.n)
    }

    /// The ref saving the tip of lineage branch `branch`, `<history>/<L>`,
    /// when the history had that lineage.
    pub fn of_branch(&self, branch: &str) -> Option<String> {
        let lineage = branch.strip_prefix(&format!("{}/", self.history))?;
        self.tips
            .contains_key(lineage)
            .then(|| format!("{}/{lineage}", self.set()))
    }

    /// Before a lineage branch moves or is deleted: the whole set written
    /// the first time, each ref new, so that a command taking the same
    /// number at the same time is refused before it moves anything (S4).
    /// With `dry_run`, only noted.
    pub fn take(&self, repo: &gix::Repository) -> Result<(), Error> {
        if self.taken.replace(true) || self.dry_run {
            return Ok(());
        }
        let set = self.set();
        for (lineage, &tip) in &self.tips {
            let name = full_name(&format!("{set}/{lineage}"), "backup")?;
            store::set_ref(repo, &name, PreviousValue::MustNotExist, tip)?;
        }
        Ok(())
    }

    /// The set, once taken; none for a history that had no lineage, whose
    /// set would be empty.
    pub fn saved(&self) -> Option<Saved> {
        (self.taken.get() && !self.tips.is_empty()).then(|| Saved {
            set: self.set(),
            lineages: self.tips.keys().cloned().collect(),
        })
    }
}
