// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The combined tip, in an order the user gives (spec 0504): the lineages
//! of a history named in order, the first holding a path giving its file,
//! whole, as `protoc -I` takes a path from the first root holding it.
//! Nothing is written in the history (spec 0499 G5).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gix::ObjectId;

use crate::history::{commit_tree, files, History};
use crate::layout::DEFAULT_LINEAGE;
use crate::plugins::ItemPaths;
use crate::Error;

/// The lineages a run combines, in order, and those it leaves out, each
/// with the number of items its tip holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub named: Vec<String>,
    pub left_out: Vec<(String, usize)>,
}

impl Order {
    /// One line per lineage left out (spec 0504 S3), for standard error.
    pub fn left_out_lines(&self) -> Vec<String> {
        self.left_out
            .iter()
            .map(|(lineage, n)| {
                format!("lineage {lineage} left out: {n} files (name it with --lineage)")
            })
            .collect()
    }
}

/// The order `given` names (spec 0504 S1): each a lineage of `history`, none
/// twice; none given, `default` alone.
pub fn order(
    repo: &gix::Repository,
    history: &History,
    given: &[String],
    items: &dyn ItemPaths,
) -> Result<Order, Error> {
    if history.tips.is_empty() {
        return Err(Error::Refused(format!("{} has no history", history.name)));
    }
    let known = || history.tips.keys().cloned().collect::<Vec<_>>().join(", ");
    let named: Vec<String> = if given.is_empty() {
        vec![DEFAULT_LINEAGE.to_string()]
    } else {
        given.to_vec()
    };
    for (n, lineage) in named.iter().enumerate() {
        if !history.tips.contains_key(lineage) {
            return Err(Error::Refused(format!(
                "{}: no lineage {lineage:?}; its lineages: {}",
                history.name,
                known()
            )));
        }
        if named[..n].contains(lineage) {
            return Err(Error::Refused(format!(
                "--lineage {lineage} given twice: name each lineage once, in order"
            )));
        }
    }
    let mut left_out = Vec::new();
    for lineage in history.tips.keys() {
        if !named.contains(lineage) {
            left_out.push((
                lineage.clone(),
                tip_items(repo, history, lineage, items)?.len(),
            ));
        }
    }
    Ok(Order { named, left_out })
}

/// A lineage's tip's items, path and blob, in tree order.
pub fn tip_items(
    repo: &gix::Repository,
    history: &History,
    lineage: &str,
    items: &dyn ItemPaths,
) -> Result<Vec<(String, ObjectId)>, Error> {
    let tip = history.tips[lineage];
    Ok(files(repo, commit_tree(repo, tip)?, "")?
        .into_iter()
        .filter(|(path, _)| items.is_item(path))
        .collect())
}

/// The combined tip (spec 0504 S2): each item path from the first lineage
/// named whose tip holds it, with that lineage.
pub fn combined(
    repo: &gix::Repository,
    history: &History,
    order: &Order,
    items: &dyn ItemPaths,
) -> Result<BTreeMap<String, (String, ObjectId)>, Error> {
    let mut out = BTreeMap::new();
    for lineage in &order.named {
        for (path, blob) in tip_items(repo, history, lineage, items)? {
            out.entry(path).or_insert_with(|| (lineage.clone(), blob));
        }
    }
    Ok(out)
}

/// The named lineages' tips laid out for a builder (spec 0504 S4):
/// `out/<lineage>/`, each holding its tip's items, in order; `out` new or
/// empty. The roots, in order.
pub fn roots(
    repo: &gix::Repository,
    history: &History,
    order: &Order,
    items: &dyn ItemPaths,
    out: &Path,
) -> Result<Vec<PathBuf>, Error> {
    if out.exists() && std::fs::read_dir(out)?.next().is_some() {
        return Err(Error::Refused(format!(
            "{}: not empty; give a new or empty directory, so that roots of two runs never mix",
            out.display()
        )));
    }
    let mut dirs = Vec::new();
    for lineage in &order.named {
        let dir = out.join(lineage);
        std::fs::create_dir_all(&dir)?;
        for (path, blob) in tip_items(repo, history, lineage, items)? {
            let target = dir.join(&path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let data = repo.find_blob(blob).map_err(Error::git)?.data.clone();
            std::fs::write(target, data)?;
        }
        dirs.push(dir);
    }
    Ok(dirs)
}
