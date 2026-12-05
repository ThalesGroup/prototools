// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The commands as library functions (spec 0536): `settle`, `lineage set`,
//! `unset`, `list`, `roots`. Each takes plain options and returns an
//! outcome holding everything the command line says; [`render`] turns an
//! outcome into the command line's text. Nothing here prints, reads the
//! argument vector, an environment variable or standard input, or exits:
//! our command line (`cli`) and a front end's call the same functions.

pub mod render;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::cli::{item_paths, Kit};
use crate::history::{self, Cutoff, Plugins, Producer, Settled, Start};
use crate::layout::DEFAULT_LINEAGE;
use crate::lineage::Stated;
use crate::Error;

// ── settle ──────────────────────────────────────────────────────────────

/// `settle`'s options (S2). Start from [`Default`], our command line's
/// defaults, and assign the fields you offer: the struct is
/// `#[non_exhaustive]`, so an option added later breaks no caller.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct SettleOptions {
    /// The history branch; the current one when `None`.
    pub into: Option<String>,
    pub cutoff: Cutoff,
    /// The settling window, in days.
    pub settling_days: u32,
    pub dry_run: bool,
    /// Canonicalize every item, trusting no history commit (spec 0464 S4).
    pub verify_canon: bool,
    /// Keep what `--stats` reports ([`render::stats`]).
    pub stats: bool,
    /// The snapshots to settle; every one not yet in the history when empty.
    pub branches: Vec<String>,
    /// The research options, left at [`Default`] by a front end.
    pub research: SettleResearch,
}

impl Default for SettleOptions {
    fn default() -> Self {
        SettleOptions {
            into: None,
            cutoff: Cutoff::Auto,
            settling_days: 60,
            dry_run: false,
            verify_canon: false,
            stats: false,
            branches: Vec::new(),
            research: SettleResearch::default(),
        }
    }
}

/// `settle`'s research options (S2): the sort's phases and limits, its
/// starting order, its comparator and window, and what the highs phase
/// keeps for the files [`render::arrows`] and [`render::verdicts`] write.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettleResearch {
    /// `--phase`: `None` for the legacy order, an empty list for none.
    pub phases: Option<Vec<seriation::Step>>,
    /// `--highs-limit`; the sort's default when `None`. Zero is refused.
    pub highs_limit: Option<Duration>,
    /// `--highs-cap`; the sort's default when `None`.
    pub highs_cap: Option<usize>,
    /// `--separate-producers`.
    pub separate_producers: Option<Producer>,
    /// `--highs-sources`; the sort's default when `None`.
    pub highs_sources: Option<seriation::Sources>,
    /// Keep the highs phase's arrows (`--highs-arrows-out`).
    pub highs_arrows: bool,
    /// Keep the highs phase's verdicts per file (`--highs-verdicts-out`).
    pub highs_verdicts: bool,
    /// `--highs-verdicts-pairs`: only these pairs' verdicts.
    pub highs_verdicts_pairs: Option<Vec<(String, String)>>,
    /// `--start`: the order the sort starts from.
    pub start: Option<Start>,
    /// `--comparator`: the kit's default when `None`.
    pub comparator: Option<String>,
    /// `--window`; the sort's default (30 days) when `None`.
    pub window: Option<Duration>,
}

/// What `settle` did, or would do with `dry_run` (S1).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettleOutcome {
    pub settled: Settled,
    pub dry_run: bool,
    /// Whether `stats` was asked: [`render::settle`] then prints them.
    pub stats: bool,
    /// The starting order's identities not being sorted, ignored.
    pub start_ignored: usize,
    /// `highs_verdicts_pairs`' pairs not sorted together in one lineage,
    /// ignored.
    pub pairs_ignored: usize,
    /// The history's record ref, when a record was written.
    pub recorded_in: Option<String>,
}

impl SettleOutcome {
    /// The items a history commit's marker wrongly claims canonical (spec
    /// 0464 S4), every lineage's.
    pub fn not_canonical(&self) -> Vec<&str> {
        self.settled
            .lineages
            .iter()
            .flat_map(|r| r.false_markers.iter().map(String::as_str))
            .collect()
    }
}

/// `settle` (S1). Refused under `verify_canon` when items are not
/// canonical: [`Error::NotCanonical`] holds them and the outcome, the
/// history being written before the check, as the command line always did.
pub fn settle(
    repo: &gix::Repository,
    kit: &Kit,
    options: &SettleOptions,
) -> Result<SettleOutcome, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    let r = &options.research;
    let comparator = choose_comparator(kit, r.comparator.as_deref())?;
    let defaults = seriation::Settings::default();
    let exact_limit = match r.highs_limit {
        Some(d) if d.is_zero() => {
            return Err(Error::Refused(format!(
                "--highs-limit {}: a positive number of seconds",
                d.as_secs_f64()
            )))
        }
        Some(d) => d,
        None => defaults.exact_limit,
    };
    let sources = r.highs_sources.unwrap_or(defaults.sources);
    if (sources.deps || sources.pins) && kit.dominance.is_none() {
        return Err(Error::Refused(
            "--highs-sources deps or pins: this front end reads no build info or pins; \
             git seriate-fdp does (spec 0517 S13)"
                .into(),
        ));
    }
    if let Some(start) = &r.start {
        let mut seen = HashSet::new();
        if let Some(twice) = start.identities.iter().find(|id| !seen.insert(id.as_str())) {
            return Err(Error::Refused(format!(
                "the starting order: {twice} is named twice"
            )));
        }
    }
    let item_paths = item_paths(repo, kit);
    let core = history::Options {
        into: options.into.clone(),
        cutoff: options.cutoff,
        settling_days: options.settling_days,
        dry_run: options.dry_run,
        branches: options.branches.clone(),
        sort: seriation::Settings {
            phases: r.phases.clone(),
            // The graph built for the reports `stats` keeps (spec 0510 S6).
            score_edges: options.stats,
            window: r.window.unwrap_or(defaults.window),
            exact_limit,
            exact_cap: r.highs_cap.unwrap_or(defaults.exact_cap),
            separate_producers: r.separate_producers.is_some(),
            sources,
            exact_arrows: r.highs_arrows,
            exact_verdicts: r
                .highs_verdicts
                .then_some(seriation::VerdictScope::BothWays),
            ..seriation::Settings::default()
        },
        producer: r.separate_producers,
        verdict_pairs: r.highs_verdicts_pairs.clone(),
        plugins: Plugins {
            renderer: kit.renderer.as_ref(),
            canonicalizer: kit.canonicalizer.as_ref(),
            item_paths: &item_paths,
            comparator,
            legacy: kit.legacy.as_deref(),
            dominance: kit.dominance.as_deref(),
        },
        verify_canon: options.verify_canon,
        verbose: kit.verbose,
        start: r.start.clone(),
    };
    let settled = history::settle(repo, &core)?;
    let start_ignored = match &r.start {
        Some(start) => {
            let sorted: HashSet<&str> = settled
                .lineages
                .iter()
                .flat_map(|l| l.sorted.iter().map(|(id, _)| id.as_str()))
                .collect();
            start
                .identities
                .iter()
                .filter(|id| !sorted.contains(id.as_str()))
                .count()
        }
        None => 0,
    };
    let pairs_ignored = r
        .highs_verdicts_pairs
        .as_deref()
        .map_or(0, |pairs| pairs_not_sorted_together(pairs, &settled));
    let recorded_in = match settled.record {
        Some(_) => Some(
            crate::layout::record_ref(&settled.history)?
                .as_bstr()
                .to_string(),
        ),
        None => None,
    };
    let outcome = SettleOutcome {
        settled,
        dry_run: options.dry_run,
        stats: options.stats,
        start_ignored,
        pairs_ignored,
        recorded_in,
    };
    let items = outcome.not_canonical().len();
    if items > 0 {
        return Err(Error::NotCanonical {
            items,
            outcome: Box::new(outcome),
        });
    }
    Ok(outcome)
}

/// `--comparator NAME` (spec 0512 S6): the kit's default when none is
/// named, else the one of that name; refused, listing them, when none has
/// it.
pub(crate) fn choose_comparator<'k>(
    kit: &'k Kit,
    name: Option<&str>,
) -> Result<&'k dyn seriation::Comparator, Error> {
    let Some(name) = name else {
        return Ok(kit.comparator.as_ref());
    };
    let all: Vec<&dyn seriation::Comparator> = std::iter::once(kit.comparator.as_ref())
        .chain(kit.comparators.iter().map(|c| c.as_ref()))
        .collect();
    all.iter()
        .find(|c| c.name() == name)
        .copied()
        .ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|c| c.name()).collect();
            Error::Refused(format!(
                "--comparator {name}: no such comparator here; there are: {}",
                names.join(", ")
            ))
        })
}

/// The pairs whose two snapshots no lineage sorted together.
fn pairs_not_sorted_together(pairs: &[(String, String)], settled: &Settled) -> usize {
    let lineage_of: HashMap<&str, usize> = settled
        .lineages
        .iter()
        .enumerate()
        .flat_map(|(l, r)| r.sorted.iter().map(move |(id, _)| (id.as_str(), l)))
        .collect();
    pairs
        .iter()
        .filter(|(a, b)| {
            let (la, lb) = (lineage_of.get(a.as_str()), lineage_of.get(b.as_str()));
            la.is_none() || la != lb
        })
        .count()
}

// ── lineage ─────────────────────────────────────────────────────────────

/// `lineage list`'s options.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListOptions {
    /// Only this lineage's statements.
    pub lineage: Option<String>,
}

/// One statement in force.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineageRow {
    pub identity: String,
    pub lineage: String,
}

/// `lineage list` (S1): the statements in force, those of
/// `options.lineage` only when given.
pub fn lineage_list(
    repo: &gix::Repository,
    kit: &Kit,
    options: &ListOptions,
) -> Result<Vec<LineageRow>, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    Ok(crate::lineage::read(repo)?
        .lineages
        .into_iter()
        .filter(|(_, l)| options.lineage.as_deref().is_none_or(|n| n == l))
        .map(|(identity, lineage)| LineageRow { identity, lineage })
        .collect())
}

/// Where statements come from: it names the record's message (S3), from
/// this fixed set, never a caller's string, which could carry a local path
/// into a shared record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Origin {
    /// `set NAME IDENTITY...`: every statement names the same lineage.
    Named,
    /// `unset IDENTITY...`: every statement names `default`.
    Unset,
    /// `set --from -`.
    Stdin,
    /// `set --from FILE`.
    File,
    /// A front end's statements, from neither: `set by a front end`.
    #[default]
    Caller,
}

/// `lineage set` and `unset`'s options (S3).
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetOptions {
    /// `(identity, lineage)`; [`crate::lineage::parse_statements`] reads
    /// them from a text.
    pub statements: Vec<(String, String)>,
    pub origin: Origin,
    pub dry_run: bool,
}

/// What `lineage set` or `unset` did, or would do with `dry_run`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetOutcome {
    pub stated: Stated,
    pub dry_run: bool,
}

/// `lineage set` and `unset` (S1, S3).
pub fn lineage_set(
    repo: &gix::Repository,
    kit: &Kit,
    options: &SetOptions,
) -> Result<SetOutcome, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    let statements = &options.statements;
    let lineages: HashSet<&str> = statements.iter().map(|(_, l)| l.as_str()).collect();
    let command = match options.origin {
        Origin::Unset => {
            if lineages.iter().any(|l| *l != DEFAULT_LINEAGE) {
                return Err(Error::Refused(format!(
                    "lineage unset: every statement names {DEFAULT_LINEAGE:?}"
                )));
            }
            "unset".to_string()
        }
        origin => {
            if lineages.contains(DEFAULT_LINEAGE) {
                crate::layout::check_lineage_name(DEFAULT_LINEAGE)?;
            }
            match origin {
                Origin::Named => {
                    let [name] = lineages.iter().collect::<Vec<_>>()[..] else {
                        return Err(Error::Refused(
                            "lineage set NAME: every statement names one lineage".into(),
                        ));
                    };
                    format!("set {name}")
                }
                Origin::Stdin => "set --from -".to_string(),
                Origin::File => "set --from FILE".to_string(),
                _ => "set by a front end".to_string(),
            }
        }
    };
    let stated = crate::lineage::state(
        repo,
        statements,
        &command,
        options.dry_run,
        kit.legacy.as_deref(),
    )?;
    Ok(SetOutcome {
        stated,
        dry_run: options.dry_run,
    })
}

// ── roots ───────────────────────────────────────────────────────────────

/// `roots`' options.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RootsOptions {
    /// The history; the current branch's when `None`.
    pub into: Option<String>,
    /// The lineages to combine, in order; `default` alone when empty.
    pub lineages: Vec<String>,
    /// A new or empty directory, absolute: `out/<lineage>/` for each.
    pub out: PathBuf,
}

/// What `roots` wrote.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootsOutcome {
    /// The roots, in order, as `protoc -I` takes them.
    pub dirs: Vec<PathBuf>,
    /// The lineages combined, and those of the history left out, each with
    /// its tip's number of files.
    pub order: crate::combine::Order,
}

/// `roots` (S1). `options.out` must be absolute: no function depends on
/// the process's current directory.
pub fn roots(
    repo: &gix::Repository,
    kit: &Kit,
    options: &RootsOptions,
) -> Result<RootsOutcome, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    absolute(&options.out, "roots out")?;
    let item_paths = item_paths(repo, kit);
    let name = history::resolve_history(repo, options.into.as_deref())?;
    let history = history::read_history(repo, &name)?;
    let order = crate::combine::order(repo, &history, &options.lineages, &item_paths)?;
    let dirs = crate::combine::roots(repo, &history, &order, &item_paths, &options.out)?;
    Ok(RootsOutcome { dirs, order })
}

/// A path an option gives, refused when relative (S1).
fn absolute(path: &Path, what: &str) -> Result<(), Error> {
    if path.is_absolute() {
        Ok(())
    } else {
        Err(Error::Refused(format!(
            "{what} {}: a relative path; give an absolute one",
            path.display()
        )))
    }
}
