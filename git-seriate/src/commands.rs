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

// ── accept (spec 0500 S3) ───────────────────────────────────────────────

/// Which undecided snapshots `accept` takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accepting {
    /// Those matching these identities or globs, each matching one at least.
    Patterns(Vec<String>),
    /// These, each with the commit accepted (`--from`'s lines).
    Pairs(Vec<(String, gix::ObjectId)>),
}

/// What `accept` recorded, or would with `dry_run`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptOutcome {
    /// Identity and commit (hexadecimal), in the record's order.
    pub accepted: Vec<(String, String)>,
    pub dry_run: bool,
}

/// `--from`'s lines, `<identity> <commit>`; `source` names them in an error.
pub fn accept_pairs(text: &str, source: &str) -> Result<Vec<(String, gix::ObjectId)>, Error> {
    let mut chosen = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed = line.split_once(' ').and_then(|(i, c)| {
            gix::ObjectId::from_hex(c.trim().as_bytes())
                .ok()
                .map(|c| (i.to_string(), c))
        });
        match parsed {
            Some(entry) => chosen.push(entry),
            None => {
                return Err(Error::Refused(format!(
                    "{source}: line {}: expected `<identity> <commit>`: {line:?}",
                    n + 1
                )))
            }
        }
    }
    Ok(chosen)
}

/// `accept` (spec 0500 S3): record the undecided snapshots `chosen` names
/// as accepted, with `reason`.
pub fn accept(
    repo: &gix::Repository,
    kit: &Kit,
    chosen: &Accepting,
    reason: &str,
    dry_run: bool,
) -> Result<AcceptOutcome, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    let legacy = kit.legacy.as_deref();
    let meeter = crate::cli::meeter(repo, kit)?;
    let chosen: Vec<(String, gix::ObjectId)> = match chosen {
        Accepting::Pairs(pairs) => pairs.clone(),
        Accepting::Patterns(identities) => {
            if identities.is_empty() {
                return Err(Error::Refused(
                    "accept: give IDENTITY..., or --from FILE".into(),
                ));
            }
            let undecided = crate::meet::undecided_in_store(repo, &meeter, legacy)?;
            for p in identities {
                if !undecided
                    .iter()
                    .any(|m| &m.identity == p || crate::plugins::glob_matches(p, &m.identity))
                {
                    return Err(Error::Refused(format!(
                        "no undecided snapshot matches {p:?}: nothing accepted"
                    )));
                }
            }
            undecided
                .into_iter()
                .filter(|m| {
                    identities
                        .iter()
                        .any(|p| p == &m.identity || crate::plugins::glob_matches(p, &m.identity))
                })
                .map(|m| (m.identity, m.commit))
                .collect()
        }
    };
    let lines = crate::meet::accept(repo, &meeter, &chosen, reason, dry_run, legacy)?;
    Ok(AcceptOutcome {
        accepted: lines
            .iter()
            .map(|line| {
                let mut fields = line.split('\t');
                let identity = fields.next().unwrap_or("").to_string();
                let commit = fields.next().unwrap_or("").to_string();
                (identity, commit)
            })
            .collect(),
        dry_run,
    })
}

// ── Spec 0537: score, list, forget, prune, compact, add, import ─────────

/// `score`'s options (0537 S3).
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScoreOptions {
    /// The history; the current branch's when `None`.
    pub into: Option<String>,
    /// Only this lineage of the history.
    pub lineage: Option<String>,
    /// These snapshots, in this order; the history's lineages when empty.
    pub order: Vec<String>,
    /// `--comparator`: the kit's default when `None`.
    pub comparator: Option<String>,
    /// `--window`; the sort's default (30 days) when `None`.
    pub window: Option<Duration>,
}

/// What `score` found.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreOutcome {
    pub scored: Vec<history::ScoredOrder>,
    /// The comparator's name, for the versions it couldn't read.
    pub comparator: String,
}

/// `score` (0537 S3): nothing is written.
pub fn score(
    repo: &gix::Repository,
    kit: &Kit,
    options: &ScoreOptions,
) -> Result<ScoreOutcome, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    let comparator = choose_comparator(kit, options.comparator.as_deref())?;
    let what = if options.order.is_empty() {
        history::Scoring::History {
            into: options.into.clone(),
            lineage: options.lineage.clone(),
        }
    } else {
        history::Scoring::Order(options.order.clone())
    };
    let item_paths = item_paths(repo, kit);
    let plugins = Plugins {
        renderer: kit.renderer.as_ref(),
        canonicalizer: kit.canonicalizer.as_ref(),
        item_paths: &item_paths,
        comparator,
        legacy: kit.legacy.as_deref(),
        dominance: kit.dominance.as_deref(),
    };
    let defaults = seriation::Settings::default();
    let settings = seriation::Settings {
        window: options.window.unwrap_or(defaults.window),
        ..defaults
    };
    Ok(ScoreOutcome {
        scored: history::score(repo, &what, &settings, &plugins)?,
        comparator: comparator.name().to_string(),
    })
}

/// `list`'s options.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListStoreOptions {
    /// The record-only snapshots instead.
    pub record_only: bool,
}

/// One snapshot of the store.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreRow {
    pub identity: String,
}

/// `list` (0537 S3): the store's snapshots, or its record-only ones.
pub fn list(
    repo: &gix::Repository,
    kit: &Kit,
    options: &ListStoreOptions,
) -> Result<Vec<StoreRow>, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    Ok(crate::store::list_with(repo, kit.legacy.as_deref())?
        .into_iter()
        .filter(|l| l.block.contents.is_none() == options.record_only)
        .map(|l| StoreRow {
            identity: l.identity,
        })
        .collect())
}

/// `forget`'s optional arguments; the identities and the reason are
/// parameters (0537 S2).
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForgetOptions {
    /// The history; the current branch's when `None`.
    pub into: Option<String>,
    pub dry_run: bool,
}

/// What `forget` did, or would do with `dry_run`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgetOutcome {
    pub forgotten: history::Forgotten,
    /// The history's name, resolved.
    pub history: String,
    pub dry_run: bool,
}

/// `forget` (0537 S2): the snapshots `identities` names, **globs** (`*`
/// forgets every snapshot of the history: explicit, and the operation
/// takes a backup set, spec 0505), forgotten with `reason`. An empty
/// `identities` is refused.
pub fn forget(
    repo: &gix::Repository,
    kit: &Kit,
    identities: &[String],
    reason: &str,
    options: &ForgetOptions,
) -> Result<ForgetOutcome, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    if identities.is_empty() {
        return Err(Error::Refused(
            "forget: name the snapshots to forget, by identity or glob".into(),
        ));
    }
    let item_paths = item_paths(repo, kit);
    let forgotten = history::forget(
        repo,
        &history::ForgetOptions {
            into: options.into.clone(),
            patterns: identities.to_vec(),
            reason: reason.to_string(),
            dry_run: options.dry_run,
            sort: seriation::Settings::default(),
            plugins: Plugins {
                renderer: kit.renderer.as_ref(),
                canonicalizer: kit.canonicalizer.as_ref(),
                item_paths: &item_paths,
                comparator: kit.comparator.as_ref(),
                legacy: kit.legacy.as_deref(),
                dominance: kit.dominance.as_deref(),
            },
        },
    )?;
    Ok(ForgetOutcome {
        forgotten,
        history: history::resolve_history(repo, options.into.as_deref())?,
        dry_run: options.dry_run,
    })
}

/// What `prune` deletes (0537 S2): spelled out, never a default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prune {
    /// Every snapshot of the store (every record-only one with
    /// `record_only`), **held by a history or not**: what `prune` with no
    /// glob deletes today (`store::to_prune`).
    All,
    /// The snapshots whose identity matches this glob.
    Glob(String),
}

/// `prune`'s optional arguments.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PruneOptions {
    /// The record-only snapshots instead.
    pub record_only: bool,
    /// Delete nothing: the outcome lists what would be (spec 0538 S2).
    pub dry_run: bool,
}

/// One snapshot deleted, or that would be (spec 0538 S3).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrunedRow {
    pub identity: String,
    /// Whether a history holds it: if not, it cannot be rebuilt.
    pub held: bool,
}

/// What `prune` deleted, or would with `dry_run`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneOutcome {
    pub deleted: Vec<PrunedRow>,
    /// Of those, how many had a raw form their history doesn't hold (spec
    /// 0500 S5): it rebuilds them as it holds them.
    pub raw_forms_lost: usize,
    pub dry_run: bool,
}

impl PruneOutcome {
    /// How many no history holds: lost for good.
    pub fn held_by_none(&self) -> usize {
        self.deleted.iter().filter(|r| !r.held).count()
    }
}

/// `prune` (0537 S2, 0538): no backup set, as today; with `dry_run`,
/// nothing deleted.
pub fn prune(
    repo: &gix::Repository,
    kit: &Kit,
    selection: Prune,
    options: &PruneOptions,
) -> Result<PruneOutcome, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    let legacy = kit.legacy.as_deref();
    let glob = match &selection {
        Prune::All => None,
        Prune::Glob(g) => Some(g.as_str()),
    };
    let selected = crate::store::to_prune(repo, glob, options.record_only, legacy)?;
    // Raw forms are lost by design (spec 0500 S5): said, not refused.
    let raw_forms_lost = crate::meet::raw_forms_lost(repo, &selected, legacy)?;
    let held = crate::meet::held_identities(repo, legacy)?;
    let identities = if options.dry_run {
        selected.into_iter().map(|l| l.identity).collect()
    } else {
        crate::store::prune(repo, glob, options.record_only, legacy)?
    };
    Ok(PruneOutcome {
        deleted: identities
            .into_iter()
            .map(|identity| PrunedRow {
                held: held.contains(&identity),
                identity,
            })
            .collect(),
        raw_forms_lost,
        dry_run: options.dry_run,
    })
}

/// `compact`'s optional arguments; the cutoff is a parameter (0537 S2).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactOptions {
    /// The history; the current branch's when `None`.
    pub into: Option<String>,
    /// 1 (lossless), 2 or 3.
    pub level: u8,
    pub dry_run: bool,
}

impl Default for CompactOptions {
    fn default() -> Self {
        CompactOptions {
            into: None,
            level: 1,
            dry_run: false,
        }
    }
}

/// What `compact` did, or would do with `dry_run`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactOutcome {
    pub compacted: crate::compact::Compacted,
    pub dry_run: bool,
}

/// `compact` (0537 S2). `cutoff` is in seconds since the epoch: commits
/// built at or after it are kept, the history before it compacted, so a
/// cutoff in the future compacts the whole history (not refused, as
/// `--cutoff` with a future date today).
pub fn compact(
    repo: &gix::Repository,
    kit: &Kit,
    cutoff: i64,
    options: &CompactOptions,
) -> Result<CompactOutcome, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    let compacted = crate::compact::compact(
        repo,
        &crate::compact::Options {
            into: options.into.clone(),
            cutoff,
            level: options.level,
            dry_run: options.dry_run,
            verbose: kit.verbose,
        },
        &crate::compact::Plugins {
            legacy: kit.legacy.as_deref(),
            renderer: kit.renderer.as_ref(),
            canonicalizer: kit.canonicalizer.as_ref(),
        },
    )?;
    Ok(CompactOutcome {
        compacted,
        dry_run: options.dry_run,
    })
}

/// What a command's meetings with the histories found (spec 0500; 0537
/// S6): the snapshots refused, typed, and the report's lines for standard
/// error, diagnostics only (labels that differed, pins and build info not
/// recorded).
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MeetingReport {
    pub refused: Vec<crate::meet::Meeting>,
    pub lines: Vec<String>,
    /// The refusal's text, as the command line says it, when any was
    /// refused.
    pub refusal: Option<String>,
}

impl MeetingReport {
    fn of(meeter: &crate::meet::Meeter, kit: &Kit) -> Self {
        let mut lines = meeter.labels_report(kit.verbose);
        lines.extend(meeter.pins_report(kit.verbose));
        lines.extend(meeter.builds_report(kit.verbose));
        MeetingReport {
            refused: meeter.refused.borrow().clone(),
            lines,
            refusal: meeter.refusal().map(|e| e.to_string()),
        }
    }
}

/// A meeting's refusal (0537 S6): the outcome of the command it ended,
/// holding what was written before it.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    Add(AddOutcome),
    Import(ImportOutcome),
}

impl Refused {
    /// The meeting that refused, whichever command it ended.
    pub fn meeting(&self) -> &MeetingReport {
        match self {
            Refused::Add(o) => &o.meeting,
            Refused::Import(o) => &o.meeting,
        }
    }
}

/// `add`'s optional arguments: none yet.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddOptions {}

/// What `add` did.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddOutcome {
    pub added: crate::store::Added,
    pub meeting: MeetingReport,
}

/// A snapshot checked (0537 S5), whichever route built it: item paths
/// relative, with no empty, `.` or `..` component, each once. An item
/// under a `.git` component is not refused here: the store rejects it, as
/// it always did, with a warning, and adds the rest. The identity is
/// checked where its ref is made.
pub fn check_snapshot(snapshot: &crate::store::NewSnapshot) -> Result<(), Error> {
    let mut seen = HashSet::new();
    for item in &snapshot.items {
        let path = item.path.as_str();
        let bad = path.starts_with('/')
            || path
                .split('/')
                .any(|c| c.is_empty() || c == "." || c == "..");
        if bad {
            return Err(Error::Refused(format!(
                "{}: item {path:?}: a relative path, with no empty, `.` or `..` part",
                snapshot.source.identity
            )));
        }
        if !seen.insert(path) {
            return Err(Error::Refused(format!(
                "{}: item {path:?} given twice",
                snapshot.source.identity
            )));
        }
    }
    Ok(())
}

/// `add` (0537 S3, S5, S6): the snapshot checked, then added to the store,
/// met with its history if one holds it. Refused there: nothing written,
/// the store and the history as before the call, and
/// [`Error::MeetingRefused`] says why.
pub fn add(
    repo: &gix::Repository,
    kit: &Kit,
    snapshot: crate::store::NewSnapshot,
    _options: &AddOptions,
) -> Result<AddOutcome, Error> {
    crate::cli::refuse_former_layout(repo, kit)?;
    check_snapshot(&snapshot)?;
    let meeter = crate::cli::meeter(repo, kit)?;
    let added = crate::store::add_to(&mut crate::store::Sink::Repo(repo), snapshot, Some(&meeter))?;
    let outcome = AddOutcome {
        added,
        meeting: MeetingReport::of(&meeter, kit),
    };
    if outcome.meeting.refusal.is_some() {
        return Err(Error::MeetingRefused(Box::new(Refused::Add(outcome))));
    }
    Ok(outcome)
}

/// `add --tar-out` (0537 S4): the snapshot checked, then written to an
/// archive of a bare repository, built whole in memory; no repository, no
/// meeting (spec 0466).
pub fn add_to_archive(
    snapshot: crate::store::NewSnapshot,
) -> Result<(crate::store::Added, crate::archive::Archive), Error> {
    check_snapshot(&snapshot)?;
    let mut archive = crate::archive::Archive::new();
    let added = crate::store::add_to(
        &mut crate::store::Sink::Archive(&mut archive),
        snapshot,
        None,
    )?;
    Ok((added, archive))
}

/// `import`'s optional arguments: none yet.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportOptions {}

/// One repository imported.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedFrom {
    pub from: PathBuf,
    pub imported: crate::store::Imported,
    /// Its meeting's diagnostics (nothing refused: a refusal stops the
    /// call).
    pub meeting: MeetingReport,
}

/// What `import` did.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutcome {
    /// The repositories imported, in order.
    pub imported: Vec<ImportedFrom>,
    /// After a refusal, the repositories not attempted.
    pub not_attempted: Vec<PathBuf>,
    /// The refusing repository's meeting; empty when none refused.
    pub meeting: MeetingReport,
}

/// `import` (0537 S3, S6): each repository's snapshots copied, those its
/// histories hold met first. Each repository's are all decided before any
/// is copied: a refusal copies nothing of that repository and stops the
/// call, with [`Error::MeetingRefused`] — **after writes**: the
/// repositories before it stay imported, in its outcome's `imported`.
/// Every path must be absolute.
pub fn import(
    repo: &gix::Repository,
    kit: &Kit,
    from: &[PathBuf],
    _options: &ImportOptions,
) -> Result<ImportOutcome, Error> {
    for path in from {
        absolute(path, "import")?;
    }
    let mut outcome = ImportOutcome {
        imported: Vec::new(),
        not_attempted: Vec::new(),
        meeting: MeetingReport::default(),
    };
    for (i, path) in from.iter().enumerate() {
        let meeter = crate::cli::meeter(repo, kit)?;
        let result = crate::store::import(repo, path, kit.legacy.as_deref(), Some(&meeter));
        let meeting = MeetingReport::of(&meeter, kit);
        match result {
            Ok(imported) => outcome.imported.push(ImportedFrom {
                from: path.clone(),
                imported,
                meeting,
            }),
            Err(_) if meeting.refusal.is_some() => {
                outcome.meeting = meeting;
                outcome.not_attempted = from[i + 1..].to_vec();
                return Err(Error::MeetingRefused(Box::new(Refused::Import(outcome))));
            }
            Err(e) => return Err(e),
        }
    }
    Ok(outcome)
}
