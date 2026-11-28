// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `advise` over a history's lineages, read as the consumer combines them,
//! in the order it gives (spec 0503, 0504): each lineage read as one is,
//! each path taken from the first lineage holding it, and the names
//! several lineages hold reported.

use std::collections::BTreeMap;

use git_seriate::cli::Kit;
use git_seriate::combine::Order;
use git_seriate::history::History;
use git_seriate::Error;

use super::{read_branch, Input, SnapshotFile, Source};

/// A descriptor's name several named lineages hold (spec 0503 S4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlap {
    /// The name's path, `a/b.pb`, a `~N` copy counted under it.
    pub name: String,
    /// The first lineage named holding it, whose version the build reads.
    pub winner: String,
    pub others: Vec<String>,
    /// Every other version the same as the winner's once canonical.
    pub same: bool,
    /// The winner's version dated no older than any other's (S4a).
    pub winner_newest: bool,
    /// Some version dated by its writer, no source holding it (S4a).
    pub by_writer: bool,
}

/// The combined reading: `advise`'s input over it, each path's lineage, and
/// the overlaps.
pub struct Combined {
    pub input: Input,
    pub lineage_of: BTreeMap<String, String>,
    pub overlaps: Vec<Overlap>,
}

/// One lineage's version of a name: its lineage, its file, the lineage's
/// sources.
struct Version<'a> {
    lineage: String,
    file: &'a SnapshotFile,
    sources: &'a [Source],
}

/// A path's name: `extract`'s `~N` for a second copy left out (`a/b~2.pb`
/// is `a/b.pb`), as protoback shadows by a descriptor's name (0504 S5).
fn name_of(path: &str) -> String {
    match path.rsplit_once('.') {
        Some((stem, ext)) => match stem.rsplit_once('~') {
            Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
                format!("{base}.{ext}")
            }
            _ => path.to_string(),
        },
        None => path.to_string(),
    }
}

/// A version's date (S4a): the newest source of its lineage holding its
/// path, else its writer's time; and whether it is the writer's.
fn dated(file: &SnapshotFile, sources: &[Source]) -> (i64, bool) {
    match sources
        .iter()
        .filter(|s| s.paths.contains(&file.path))
        .map(|s| s.build_time)
        .max()
    {
        Some(t) => (t, false),
        None => (file.written_at, true),
    }
}

/// The lineages `order` names, combined (spec 0503 S2, S4).
pub fn read(
    repo: &gix::Repository,
    kit: &Kit,
    history: &History,
    order: &Order,
) -> Result<Combined, Error> {
    let mut each: Vec<(String, Input)> = Vec::new();
    for lineage in &order.named {
        each.push((
            lineage.clone(),
            read_branch(repo, kit, &history.branch(lineage))?,
        ));
    }

    // Each path from the first lineage holding it.
    let mut lineage_of: BTreeMap<String, String> = BTreeMap::new();
    let mut files = Vec::new();
    for (lineage, input) in &each {
        for file in &input.files {
            if !lineage_of.contains_key(&file.path) {
                lineage_of.insert(file.path.clone(), lineage.clone());
                files.push(file.clone());
            }
        }
    }
    // A lineage's sources keep only the paths it gives: a source of a
    // lineage that lost a path doesn't hold the version read.
    let mut sources = Vec::new();
    for (lineage, input) in &each {
        for source in &input.sources {
            let mut s = source.clone();
            s.paths.retain(|p| lineage_of.get(p) == Some(lineage));
            sources.push(s);
        }
    }

    // The names several lineages hold, each lineage's first copy of it.
    let mut versions: BTreeMap<String, Vec<Version<'_>>> = BTreeMap::new();
    for (lineage, input) in &each {
        let mut seen = std::collections::BTreeSet::new();
        for file in &input.files {
            let name = name_of(&file.path);
            if seen.insert(name.clone()) {
                versions.entry(name).or_default().push(Version {
                    lineage: lineage.clone(),
                    file,
                    sources: &input.sources,
                });
            }
        }
    }
    let mut overlaps = Vec::new();
    for (name, held) in versions {
        if held.len() < 2 {
            continue;
        }
        let canon = |f: &SnapshotFile| kit.canonicalizer.canon(&name, &f.fdp);
        let (first, rest) = (&held[0], &held[1..]);
        let first_canon = canon(first.file);
        let same = rest.iter().all(|v| canon(v.file) == first_canon);
        let (first_date, mut by_writer) = dated(first.file, first.sources);
        let mut winner_newest = true;
        for v in rest {
            let (date, writer) = dated(v.file, v.sources);
            by_writer |= writer;
            winner_newest &= first_date >= date;
        }
        overlaps.push(Overlap {
            name,
            winner: first.lineage.clone(),
            others: rest.iter().map(|v| v.lineage.clone()).collect(),
            same,
            winner_newest,
            by_writer,
        });
    }
    Ok(Combined {
        input: Input { files, sources },
        lineage_of,
        overlaps,
    })
}

#[cfg(test)]
mod tests {
    use super::name_of;

    #[test]
    fn a_tilde_copy_is_named_as_its_first() {
        assert_eq!(name_of("a/b~2.pb"), "a/b.pb");
        assert_eq!(name_of("a/b~12.pb"), "a/b.pb");
        assert_eq!(name_of("a/b.pb"), "a/b.pb");
        assert_eq!(name_of("a~x/b.pb"), "a~x/b.pb");
        assert_eq!(name_of("a/b~.pb"), "a/b~.pb");
    }
}
