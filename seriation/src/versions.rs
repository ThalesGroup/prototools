// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! One file's versions and the comparator's answers between them (spec
//! 0539): each version fetched when a comparison first needs it, once
//! (spec 0470 S3), and each ordered pair of versions compared once.

use std::collections::hash_map::Entry;
use std::collections::HashMap;

use crate::{Comparator, Containment, Contents, Error, FileId, VersionId};

/// Made for one file, dropped before the next.
pub(crate) struct FileVersions<'a> {
    file: FileId,
    comparator: &'a dyn Comparator,
    bytes: HashMap<VersionId, Vec<u8>>,
    /// By ordered pair: a comparator need not be symmetric (0539 N3).
    answers: HashMap<(VersionId, VersionId), Containment>,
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

    /// The comparator's answer for `a` against `b`, two versions of the
    /// file, computed on first use.
    pub(crate) fn compare(
        &mut self,
        contents: &mut dyn Contents,
        a: VersionId,
        b: VersionId,
    ) -> Result<Containment, Error> {
        if let Some(&answer) = self.answers.get(&(a, b)) {
            return Ok(answer);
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
        self.answers.insert((a, b), answer);
        Ok(answer)
    }
}
