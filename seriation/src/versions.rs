// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! One file's versions and the comparator's answers between them (spec
//! 0539): each version fetched when a comparison first needs it, once
//! (spec 0470 S3), and each ordered pair of versions compared once.

use std::collections::hash_map::Entry;
use std::collections::HashMap;

use crate::{Comparator, Containment, Contents, Error, FileId, VersionId};

/// Made for one file and phase, dropped before the next file. Sequential:
/// the loops that use it compare on one thread.
pub(crate) struct FileVersions<'a> {
    file: FileId,
    comparator: &'a dyn Comparator,
    bytes: HashMap<VersionId, Vec<u8>>,
    /// By ordered pair: a comparator need not be symmetric (0539 N3). The
    /// flag: the answer was checked again on its first reuse (S4).
    answers: HashMap<(VersionId, VersionId), (Containment, bool)>,
}

impl<'a> FileVersions<'a> {
    pub(crate) fn new(file: FileId, comparator: &'a dyn Comparator) -> Self {
        FileVersions {
            file,
            comparator,
            bytes: HashMap::new(),
            answers: HashMap::new(),
        }
    }

    /// The distinct ordered pairs of versions the comparator was asked
    /// about so far (S5).
    pub(crate) fn asked(&self) -> u64 {
        self.answers.len() as u64
    }

    /// The comparator's answer for `a` against `b`, two versions of the
    /// file, computed on first use.
    pub(crate) fn compare(
        &mut self,
        contents: &mut dyn Contents,
        a: VersionId,
        b: VersionId,
    ) -> Result<Containment, Error> {
        if let Some((answer, checked)) = self.answers.get_mut(&(a, b)) {
            // S4: in a debug build or our tests, the first reuse of each
            // answer asks again, so a comparator whose answer depends on
            // more than the two versions' bytes fails in its own tests.
            if cfg!(any(test, debug_assertions)) && !*checked {
                *checked = true;
                let again = self.comparator.compare(&self.bytes[&a], &self.bytes[&b]);
                assert_eq!(
                    again,
                    *answer,
                    "comparator {:?} answered {:?} then {:?} for the same two versions \
                     of a file: an answer must depend on the two versions' bytes only \
                     (spec 0539)",
                    self.comparator.name(),
                    *answer,
                    again
                );
            }
            return Ok(*answer);
        }
        for version in [a, b] {
            if let Entry::Vacant(slot) = self.bytes.entry(version) {
                slot.insert(
                    contents
                        .fetch(self.file, version)
                        .map_err(Error::Contents)?,
                );
            }
        }
        let answer = self.comparator.compare(&self.bytes[&a], &self.bytes[&b]);
        self.answers.insert((a, b), (answer, false));
        Ok(answer)
    }
}
