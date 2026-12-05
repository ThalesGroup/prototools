// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Order undated snapshots of files by how the files in them evolve (spec
//! 0451).
//!
//! A snapshot is the set of files a source held at one point of an unknown
//! history. Given each snapshot's build time, its order hint when it has
//! one, the version of each of its files, a way to fetch a version's bytes
//! and a comparator, [`sort`] returns the order that best explains them,
//! and [`score`] scores an order given, with no search (spec 0507).
//! The algorithm is described in `docs/seriation/`.
//!
//! The crate reads no repository and prints nothing: the caller owns where
//! snapshots and contents come from, and what is done with the order.

mod exact;
pub mod generate;
mod greedy;
mod interleaving;
mod kendall;
pub mod minimum;
mod order_hints;
mod state;
mod text;
mod versions;

use std::fmt;
use std::time::Duration;

use greedy::Search;

pub use text::LinesChars;

/// A file, as the caller numbers it. The crate only compares these.
pub type FileId = u32;

/// A version of a file, as the caller numbers it: two instances of a file
/// are the same version iff their `VersionId`s are equal.
pub type VersionId = u32;

/// One snapshot to order.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// Unique among the snapshots. Snapshots are loaded in its byte order,
    /// whatever order they are passed in.
    pub identity: String,
    /// Seconds since the epoch.
    pub build_time: i64,
    /// A monotonic revision number, when the source has one. `Some(0)` is a
    /// hint like any other.
    pub order_hint: Option<u64>,
    /// The files this snapshot holds, each once, with its version.
    pub items: Vec<(FileId, VersionId)>,
    /// The producers of its inputs, possibly none (spec 0516 S6). Only
    /// compared: two snapshots have different producers when both sets are
    /// non-empty and disjoint.
    pub producers: Vec<String>,
    /// Its dominance states (spec 0517 S12), compared only, never parsed.
    pub states: States,
}

/// A snapshot's dominance states (spec 0517 S12): per source, `(module,
/// rank)` pairs, sorted by module, each module once. The caller numbers
/// the modules, one numbering for both sources, and ranks each module's
/// versions in its order, equal versions one rank.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct States {
    /// From its `dep` lines.
    pub deps: Vec<(u32, u32)>,
    /// From its copies' pins.
    pub pins: Vec<(u32, u32)>,
    /// Its producers for dominance (spec 0517 S18, S19): two snapshots get
    /// a dominance verdict unless both sets are non-empty and disjoint.
    /// Compared only.
    pub producers: Vec<String>,
}

/// The exact phase's sources of arrows (spec 0517 S10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sources {
    pub containment: bool,
    pub deps: bool,
    pub pins: bool,
}

impl Default for Sources {
    /// Containment alone, 0516's phase, until 0517's acceptance is read.
    fn default() -> Self {
        Sources {
            containment: true,
            deps: false,
            pins: false,
        }
    }
}

/// Where the sort gets a version's bytes, to compare two versions of a file.
pub trait Contents {
    /// The bytes of `version` of `file`, in the form the comparator compares
    /// (canonical, spec 0450 S2). Called file by file, each distinct version
    /// of a file once; nothing fetched is kept past that file.
    fn fetch(&mut self, file: FileId, version: VersionId) -> Result<Vec<u8>, BoxError>;
}

/// Which of two versions of a file contains the other.
///
/// Asked once per ordered pair of distinct versions, per file and phase:
/// the answer is reused for every pair of instances holding those two
/// versions (spec 0539). So an answer may depend on the two versions'
/// bytes, and on the file, but not on the order of calls nor on what was
/// compared before: a cache of its own is fine, an answer that changes as
/// the cache fills is not. A debug build asks again on the first reuse of
/// each answer and panics if it differs. Its counters (`unreadable`) count
/// per file and phase.
pub trait Comparator {
    fn compare(&self, a: &[u8], b: &[u8]) -> Containment;
    /// Its name, as the command line selects it and the history's record
    /// names it (spec 0512 S6).
    fn name(&self) -> &str {
        "custom"
    }
    /// Phase 3 is done with a file: what the comparator kept for its
    /// versions can go (spec 0512 S4).
    fn end_file(&self) {}
    /// The versions it couldn't read so far, each answered `Incomparable`
    /// (spec 0512 S3).
    fn unreadable(&self) -> u64 {
        0
    }
}

/// A comparator's answer. Containment means age: the contained version is
/// the older one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Containment {
    Equal,
    /// The first is inside the second, so older.
    FirstInSecond,
    /// The second is inside the first, so older.
    SecondInFirst,
    Incomparable,
}

/// An error from a [`Contents`] implementation.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// How to sort. `Default` gives the defaults documented on each field.
#[derive(Debug, Clone)]
pub struct Settings {
    /// Phase 3 compares two instances of a file only when their build times
    /// are at most this far apart. 30 days.
    pub window: Duration,
    /// The greedy search tries this many candidates before taking the best
    /// improving move it found. 1.
    pub nom_tries: usize,
    /// It tries at most this many before declaring convergence. 20.
    pub max_tries: usize,
    /// Phase 2: place the snapshots that have an order hint in hint order,
    /// and keep them so in phases 3 and 4. Off. Not read when
    /// [`Settings::phases`] is given: listing [`Step::Hints`] is the switch.
    pub order_hints: bool,
    /// Phases to skip, for experiments. Must be the default when
    /// [`Settings::phases`] is given.
    pub skip: Skip,
    /// The share, in percent, of the snapshots whose order hint the sort is
    /// shown (the self-test, spec 0451 S4). 100.
    pub reveal_percent: u8,
    /// The phases to run, in order, each as often as listed; an empty list
    /// runs none (spec 0510 S1, S4). `None`: the legacy order, from `skip`
    /// and `order_hints` (S2).
    pub phases: Option<Vec<Step>>,
    /// The order to start from instead of the load order: the indices of
    /// the snapshots passed, each once (spec 0510 S3).
    pub start: Option<Vec<usize>>,
    /// Build phase 3's graph even when no phase uses it, so that every
    /// report carries the edge score (spec 0510 S5). Off.
    pub score_edges: bool,
    /// The exact phase's time per component (spec 0516 S1). 120 s.
    pub exact_limit: Duration,
    /// The exact phase's cap on minimum sets per component. 64.
    pub exact_cap: usize,
    /// The exact phase builds no arrow between snapshots of different
    /// producers (P). Off.
    pub separate_producers: bool,
    /// The exact phase's sources of arrows (spec 0517 S10). Containment.
    pub sources: Sources,
    /// The exact phase lists every arrow in its report (spec 0517 S14).
    /// Off.
    pub exact_arrows: bool,
    /// The exact phase lists the comparator's verdicts per file for these
    /// pairs (spec 0518). None.
    pub exact_verdicts: Option<VerdictScope>,
}

/// The snapshot pairs whose verdicts per file the exact phase lists (spec
/// 0518).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerdictScope {
    /// The pairs with files both ways (S1).
    BothWays,
    /// These pairs, as indices into the snapshots passed, whatever their
    /// verdicts (S4).
    Pairs(Vec<(usize, usize)>),
}

/// A phase that can be listed in [`Settings::phases`]. Loading isn't one:
/// it always happens, first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Phase 1: a stable sort by build time.
    BuildTime,
    /// Phase 2: the revealed snapshots placed in hint order. Its barriers
    /// bind the steps listed after it.
    Hints,
    /// Phase 3: the greedy search on the edge score.
    Containment,
    /// Phase 4: the greedy search on the straddle count.
    Interleaving,
    /// The exact phase (spec 0516): containment arrows per pair, cycles
    /// broken by UI, an order respecting every kept arrow. Never in the
    /// legacy order. `highs` on the command line, a provisional name.
    Exact,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            window: Duration::from_secs(30 * 86_400),
            nom_tries: 1,
            max_tries: 20,
            order_hints: false,
            skip: Skip::default(),
            reveal_percent: 100,
            phases: None,
            start: None,
            score_edges: false,
            exact_limit: Duration::from_secs(120),
            exact_cap: 64,
            separate_producers: false,
            sources: Sources::default(),
            exact_arrows: false,
            exact_verdicts: None,
        }
    }
}

/// Phases to skip. Loading is never skipped; phase 2 runs only with
/// [`Settings::order_hints`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Skip {
    pub build_time: bool,
    pub containment: bool,
    pub interleaving: bool,
}

/// The phases, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Load,
    BuildTime,
    OrderHints,
    Containment,
    Interleaving,
    Exact,
}

/// What one phase did, and every score after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseReport {
    pub phase: Phase,
    pub skipped: bool,
    /// `Phase::Load` only: the starting order was given
    /// ([`Settings::start`]), not the load order.
    pub given_start: bool,
    /// Snapshots moved: positions changed for phase 1, moves made for the
    /// others.
    pub moves: usize,
    /// Phase 3 and the exact phase: pairs of instances of different
    /// versions compared, and how many of them were ordered. Counted per
    /// pair of instances: the comparator is asked once per ordered pair of
    /// versions (spec 0539).
    pub comparisons: u64,
    /// The distinct ordered pairs of versions the comparator was asked
    /// about, file by file: the work `comparisons` cost (spec 0539 S5).
    pub version_pairs: u64,
    pub signals: u64,
    /// Phase 3 only: versions the comparator couldn't read (spec 0512 S3).
    pub unreadable: u64,
    /// The edge score, once phase 3 has built its graph.
    pub edge_score: Option<i64>,
    /// The interleaving score, once phase 3 or 4 has run.
    pub interleaving_score: Option<i64>,
    /// Kendall's tau against the true order hints, hidden ones included:
    /// the negated number of pairs in the opposite order to their hints.
    pub tau: i64,
    /// Phases 3 and 4: each move, in the order made.
    pub moved: Vec<Move>,
    /// The exact phase only: what it decided (spec 0516 S7).
    pub exact: Option<ExactReport>,
}

/// What the exact phase decided (spec 0516 S7). No identity: a run on a
/// corpus nobody else can read is reported as these counts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExactReport {
    /// The containment arrows between units, and the fixed arrows of hint
    /// order between blocks.
    pub arrows: usize,
    pub fixed_arrows: usize,
    /// The arrows dropped to break cycles.
    pub dropped: usize,
    /// The components with a cycle, by outcome.
    pub all: usize,
    pub over_cap: usize,
    pub partial: usize,
    pub out_of_time: usize,
    /// Per snapshot passed (its index): placed by an arrow (a kept arrow
    /// touches its unit), or by the tie rule.
    pub placed_by_arrow: Vec<bool>,
    /// The pairs of units, and those the kept arrows' closure orders.
    pub unit_pairs: u64,
    pub unit_pairs_ordered: u64,
    /// The pairs of snapshots, and of units, whose files point both ways.
    pub pairs_both_ways: u64,
    pub unit_pairs_both_ways: u64,
    /// Verdicts between members of one block against the block's order.
    pub block_verdicts_against: u64,
    /// Containment's pairs both ways, by how lopsided (spec 0517 S15): of
    /// snapshots, and of units.
    pub lopsided: Lopsided,
    pub lopsided_units: Lopsided,
    /// Containment's arrows against the incoming order, built and kept.
    pub against: Against,
    /// Of the unit pairs the kept arrows' closure orders, those the
    /// incoming order has the other way.
    pub unit_pairs_ordered_against: u64,
    /// Of the unit pairs the kept arrows order, those of two units of the
    /// same build time, either way; not in `unit_pairs_ordered_against`
    /// (spec 0517 S16).
    pub unit_pairs_ordered_on_tie: u64,
    /// Of the files of different versions compared (the phase's
    /// `comparisons`), those neither of whose versions extends the other;
    /// the ordering ones are its `signals` (spec 0517 S15).
    pub incomparable: u64,
    /// With `separate_producers` only: what separating producers did.
    pub producers: Option<ProducerCounts>,
    /// With a dominance source only (spec 0517 S9).
    pub dominance: Option<DominanceCounts>,
    /// The time spent in the exact search, all components, and per stage
    /// (1: dominance, 2: with containment).
    pub exact_time: Duration,
    pub exact_time_by_stage: [Duration; 2],
    /// With `exact_arrows` only: every arrow, as built (spec 0517 S14).
    pub arrow_list: Vec<ArrowRecord>,
    /// With `exact_verdicts` only: the comparator's verdicts per file, by
    /// pair, then file (spec 0518).
    pub verdict_list: Vec<VerdictRecord>,
    pub components: Vec<ComponentReport>,
}

/// One file's verdict on one snapshot pair (spec 0518 S1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerdictRecord {
    /// Indices into the snapshots passed, `a` first in identity order.
    pub a: usize,
    pub b: usize,
    pub file: FileId,
    pub verdict: FileVerdict,
}

/// What a file says of a pair `(a, b)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileVerdict {
    /// `a`'s version is inside `b`'s: `a` first.
    AFirst,
    BFirst,
    /// Neither version extends the other.
    Incomparable,
}

/// What separating producers did (spec 0516 S7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProducerCounts {
    /// Pairs of snapshots kept apart whose verdicts would have made an
    /// arrow.
    pub arrows_removed: u64,
    /// Snapshots with no producer, which keep their arrows.
    pub snapshots_without: usize,
}

/// How lopsided the pairs with evidence both ways are (spec 0517 S15): the
/// smaller side's share of the evidence ordering the pair (files, or
/// modules), in three classes: under 5 %, 5 to 20 %, over 20 %; and in
/// each, the pairs whose smaller side is a single file or module.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Lopsided {
    pub pairs: [u64; 3],
    pub single: [u64; 3],
}

impl Lopsided {
    /// Count a pair with `a` one way and `b` the other, both non-zero.
    pub fn add(&mut self, a: u64, b: u64) {
        let (small, total) = (a.min(b), a + b);
        let class = if small * 100 < 5 * total {
            0
        } else if small * 100 <= 20 * total {
            1
        } else {
            2
        };
        self.pairs[class] += 1;
        if small == 1 {
            self.single[class] += 1;
        }
    }
}

/// Arrows against the incoming order (spec 0517 S15): those built from a
/// unit to one the incoming order places before it, and those of them kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Against {
    pub built: usize,
    pub kept: usize,
    /// Arrows between two units of the same build time, either way, where
    /// the incoming order is only a tie order (spec 0517 S16): built, and
    /// kept. Not in `built` or `kept`.
    pub on_tie_built: usize,
    pub on_tie_kept: usize,
}

impl Against {
    /// One arrow: on a tie, against the incoming order, or neither; kept or
    /// not.
    pub fn add(&mut self, on_tie: bool, backwards: bool, kept: bool) {
        if on_tie {
            self.on_tie_built += 1;
            self.on_tie_kept += usize::from(kept);
        } else if backwards {
            self.built += 1;
            self.kept += usize::from(kept);
        }
    }
}

/// One arrow of the exact phase, as built (spec 0517 S14): between units,
/// each given as its members, indices into the snapshots passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrowRecord {
    pub from: Vec<usize>,
    pub to: Vec<usize>,
    pub source: ArrowSource,
    /// Files for containment, modules for dominance, 0 for hint order.
    pub support: u64,
    pub status: ArrowStatus,
    /// An arrow of the other source runs the other way between the same
    /// units.
    pub contradicted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowSource {
    Containment,
    Dominance,
    Hint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowStatus {
    Kept,
    /// A containment arrow agreeing with a surviving dominance arrow, kept
    /// out of stage 2 (spec 0517 S7).
    Redundant,
    /// Dropped at this stage.
    Dropped(u8),
}

/// What the dominance sources did (spec 0517 S9). Counts of unit arrows
/// unless said otherwise.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DominanceCounts {
    /// The dominance arrows built, and dropped in stage 1; of those, the
    /// ones against the hint order.
    pub built: usize,
    pub dropped: usize,
    pub dropped_against_hints: usize,
    /// Pairs of snapshots whose modules disagree, and of units.
    pub pairs_both_ways: u64,
    pub unit_pairs_both_ways: u64,
    /// After stage 1: containment arrows agreeing with a surviving
    /// dominance arrow, contradicting one, and dominance arrows with no
    /// containment arrow beside.
    pub agree: usize,
    pub contradict: usize,
    pub only_dominance: usize,
    /// The weak fixed arrows: dominance arrows by support (1, 2 to 4, 5
    /// and more); contradictions likewise, with the containment files they
    /// overruled.
    pub by_support: [usize; 3],
    pub contradictions_by_support: [usize; 3],
    pub files_overruled_by_support: [u64; 3],
    /// Snapshot pairs between different producers whose modules order them
    /// one way: the verdicts not taken (spec 0517 S18, S20).
    pub between_producers: u64,
    /// Snapshots with no module; modules left out of a snapshot because
    /// its two sources give them at different versions.
    pub snapshots_without_modules: usize,
    pub left_out_between_sources: usize,
    /// Dominance's pairs both ways by how lopsided (modules), of snapshots
    /// and of units; its arrows against the incoming order (spec 0517 S15).
    pub lopsided: Lopsided,
    pub lopsided_units: Lopsided,
    pub against: Against,
}

/// One component with a cycle: its stage, sizes, outcome, rule, and time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentReport {
    /// 1: the dominance arrows alone; 2: with containment (spec 0517 S6).
    pub stage: u8,
    pub snapshots: usize,
    pub units: usize,
    /// The droppable arrows inside it.
    pub arrows: usize,
    pub outcome: Outcome,
    pub rule: Rule,
    pub dropped: usize,
    pub time: Duration,
}

/// What the exact search returned for a component (spec 0515).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    All,
    OverCap,
    Partial,
    OutOfTime,
}

/// The rule applied to a component: the union of the minimum sets (U), or
/// the greedy rule with put-back (I).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    U,
    I,
}

/// One move of the greedy search (phases 3 and 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    /// The snapshot moved: an index into the snapshots passed to [`sort`].
    pub snapshot: usize,
    /// Its position before and after the move, 0 the oldest.
    pub from: usize,
    pub to: usize,
    /// How much the move raised the phase's score.
    pub gain: i64,
    /// Its neighbors right after the move, older and newer: indices into
    /// the snapshots passed to [`sort`].
    pub after: Option<usize>,
    pub before: Option<usize>,
}

/// The steps of a search, each naming its snapshot, replayed from `order`,
/// the order (caller indices by position) the search started from.
fn named(mut order: Vec<usize>, steps: Vec<greedy::Step>) -> Vec<Move> {
    steps
        .into_iter()
        .map(|step| {
            let (from, to) = (step.from as usize, step.to as usize);
            let snapshot = order.remove(from);
            order.insert(to, snapshot);
            Move {
                snapshot,
                from,
                to,
                gain: step.gain,
                after: to.checked_sub(1).map(|i| order[i]),
                before: order.get(to + 1).copied(),
            }
        })
        .collect()
}

/// The result of [`sort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sorted {
    /// Indices into the snapshots passed to [`sort`], oldest first.
    pub order: Vec<usize>,
    pub phases: Vec<PhaseReport>,
}

/// Why [`sort`] refused.
#[derive(Debug)]
pub enum Error {
    /// The settings contradict themselves.
    Settings(String),
    /// More snapshots or instances than the sort's indices can hold.
    Capacity(String),
    /// Two snapshots share an identity.
    DuplicateIdentity(String),
    /// A snapshot lists a file twice.
    DuplicateFile { identity: String, file: FileId },
    /// The [`Contents`] implementation failed.
    Contents(BoxError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Settings(m) | Error::Capacity(m) => f.write_str(m),
            Error::DuplicateIdentity(id) => write!(f, "two snapshots are named {id:?}"),
            Error::DuplicateFile { identity, file } => {
                write!(f, "snapshot {identity:?} lists file {file} twice")
            }
            Error::Contents(e) => write!(f, "fetching contents: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Order `snapshots` (spec 0451 S1).
pub fn sort(
    snapshots: &[Snapshot],
    contents: &mut dyn Contents,
    comparator: &dyn Comparator,
    settings: &Settings,
) -> Result<Sorted, Error> {
    check_settings(settings)?;
    check_sort_only(settings, snapshots.len())?;
    let mut state = state::SortState::load(snapshots, settings.reveal_percent)?;
    if let Some(start) = &settings.start {
        adopt_given(&mut state, start);
    }
    match &settings.phases {
        None => sort_legacy(state, contents, comparator, settings),
        Some(steps) => sort_listed(state, steps, contents, comparator, settings),
    }
}

/// The legacy order of phases, from `skip` and `order_hints` (spec 0510
/// S2): every phase reported, a skipped one as skipped.
fn sort_legacy(
    mut state: state::SortState,
    contents: &mut dyn Contents,
    comparator: &dyn Comparator,
    settings: &Settings,
) -> Result<Sorted, Error> {
    let mut load = state.report(Phase::Load, false, 0);
    load.given_start = settings.start.is_some();
    let mut phases = vec![load];

    // Phase 3's graph, built first: it doesn't depend on the order, so
    // phases 1 and 2 are scored too (spec 0507 S3).
    let graph = if settings.skip.containment && !settings.score_edges {
        None
    } else {
        Some(state.build_edges(contents, comparator, settings.window)?)
    };
    // A phase's report with the interleaving score of its order, once the
    // graph is built.
    let scored = |state: &state::SortState, mut report: PhaseReport| {
        if graph.is_some() {
            report.interleaving_score = Some(interleaving::Untangle::new(state).score());
        }
        report
    };

    // Phase 1.
    if settings.skip.build_time {
        phases.push(scored(&state, state.report(Phase::BuildTime, true, 0)));
    } else {
        let moved = state.sort_by_build_time();
        phases.push(scored(&state, state.report(Phase::BuildTime, false, moved)));
    }

    // Phase 2.
    if settings.order_hints {
        let moves = order_hints::place(&mut state);
        phases.push(scored(
            &state,
            state.report(Phase::OrderHints, false, moves),
        ));
    } else {
        phases.push(scored(&state, state.report(Phase::OrderHints, true, 0)));
    }

    // Phase 3.
    match graph {
        Some(counts) if !settings.skip.containment => {
            phases.push(containment(&mut state, settings, Some(counts)));
        }
        _ => phases.push(scored(&state, state.report(Phase::Containment, true, 0))),
    }

    // Phase 4.
    if settings.skip.interleaving {
        phases.push(state.report(Phase::Interleaving, true, 0));
    } else {
        phases.push(interleaving(&mut state, settings));
    }

    Ok(Sorted {
        order: state.order(),
        phases,
    })
}

/// The phases listed, in order, each as often as listed (spec 0510 S4,
/// S5): the starting order reported first, then each step run, each with
/// both scores of the order it leaves (the edge score when the graph is
/// built).
fn sort_listed(
    mut state: state::SortState,
    steps: &[Step],
    contents: &mut dyn Contents,
    comparator: &dyn Comparator,
    settings: &Settings,
) -> Result<Sorted, Error> {
    let mut graph = if steps.contains(&Step::Containment) || settings.score_edges {
        Some(state.build_edges(contents, comparator, settings.window)?)
    } else {
        None
    };
    let mut load = state.report(Phase::Load, false, 0);
    load.given_start = settings.start.is_some();
    load.interleaving_score = Some(interleaving::Untangle::new(&state).score());
    let mut phases = vec![load];

    // Barriers only once `Hints` has run, for the steps after it.
    let mut search = Settings {
        order_hints: false,
        ..settings.clone()
    };
    for step in steps {
        let mut report = match step {
            Step::BuildTime => {
                let moved = state.sort_by_build_time();
                state.report(Phase::BuildTime, false, moved)
            }
            Step::Hints => {
                let moves = order_hints::place(&mut state);
                search.order_hints = true;
                state.report(Phase::OrderHints, false, moves)
            }
            // The graph is built once; its counts go with the first step
            // that uses it.
            Step::Containment => containment(&mut state, &search, graph.take()),
            Step::Interleaving => interleaving(&mut state, &search),
            Step::Exact => exact::run(
                &mut state,
                contents,
                comparator,
                &search,
                search.order_hints,
            )?,
        };
        if report.interleaving_score.is_none() {
            report.interleaving_score = Some(interleaving::Untangle::new(&state).score());
        }
        phases.push(report);
    }

    Ok(Sorted {
        order: state.order(),
        phases,
    })
}

/// Phase 3's search, from the current order; `counts`, the graph's
/// comparisons, signals and unreadable versions, reported when given.
fn containment(
    state: &mut state::SortState,
    settings: &Settings,
    counts: Option<state::GraphCounts>,
) -> PhaseReport {
    let start = state.order();
    let steps = greedy::search(&mut state::EdgeSearch::new(state), settings);
    let moved = named(start, steps);
    let mut report = state.report(Phase::Containment, false, moved.len());
    report.moved = moved;
    if let Some(counts) = counts {
        report.comparisons = counts.comparisons;
        report.version_pairs = counts.version_pairs;
        report.signals = counts.signals;
        report.unreadable = counts.unreadable;
    }
    report.interleaving_score = Some(interleaving::Untangle::new(state).score());
    report
}

/// Phase 4's search, from the current order.
fn interleaving(state: &mut state::SortState, settings: &Settings) -> PhaseReport {
    let start = state.order();
    let mut untangle = interleaving::Untangle::new(state);
    let steps = greedy::search(&mut untangle, settings);
    let score = untangle.score();
    let order = untangle.order().to_vec();
    state.adopt_order(&order);
    let moved = named(start, steps);
    let mut report = state.report(Phase::Interleaving, false, moved.len());
    report.moved = moved;
    report.interleaving_score = Some(score);
    report
}

/// Put each snapshot at its place in `start`, indices of the snapshots as
/// passed (spec 0510 S3), as `score` adopts the order passed (0507 S1).
fn adopt_given(state: &mut state::SortState, start: &[usize]) {
    let mut sid_of = vec![0u32; start.len()];
    for (sid, snap) in state.snaps.iter().enumerate() {
        sid_of[snap.index] = sid as u32;
    }
    let sid_at: Vec<u32> = start.iter().map(|&i| sid_of[i]).collect();
    state.adopt_order(&sid_at);
}

/// What only [`sort`] reads (spec 0510 S1): a list of phases with the
/// default `skip`, and a `start` that is a permutation of the snapshots'
/// indices.
fn check_sort_only(settings: &Settings, n: usize) -> Result<(), Error> {
    if settings.phases.is_some() && settings.skip != Skip::default() {
        return Err(Error::Settings(
            "skip must be the default when phases are listed: the list says which run".into(),
        ));
    }
    let Some(start) = &settings.start else {
        return Ok(());
    };
    let mut seen = vec![false; n];
    for &i in start {
        if i >= n || std::mem::replace(&mut seen[i], true) {
            return Err(Error::Settings(format!(
                "start must list each of the {n} snapshots once: {i} is out of range or repeated"
            )));
        }
    }
    if start.len() != n {
        return Err(Error::Settings(format!(
            "start lists {} snapshot(s), not {n}",
            start.len()
        )));
    }
    Ok(())
}

/// The scores of one order (spec 0507 S1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scores {
    /// The snapshots scored.
    pub snapshots: usize,
    /// Phase 3's score: the negated number of edges the order contradicts.
    pub edge_score: i64,
    /// Phase 4's: the negated straddle count.
    pub interleaving_score: i64,
    /// Kendall's tau against the true order hints, as [`PhaseReport::tau`].
    pub tau: i64,
    /// Phase 3's graph: pairs of instances of different versions compared,
    /// and how many were ordered.
    pub comparisons: u64,
    /// The distinct ordered pairs of versions the comparator was asked
    /// about (spec 0539 S5).
    pub version_pairs: u64,
    pub signals: u64,
    /// Versions the comparator couldn't read (spec 0512 S3).
    pub unreadable: u64,
}

/// Score `snapshots` in the order passed, with the code [`sort`] searches
/// with (spec 0507 S1): phase 3's graph built over `settings.window`, and
/// no phase 1, no phase 2, no search. The graph depends on the build times
/// only through the window, so an undated set (one build time for all)
/// compares every pair of each file's instances; and nothing depends on
/// the identities but their being distinct. `settings.skip`,
/// `settings.order_hints`, `settings.phases`, `settings.start` and
/// `settings.score_edges` are not read.
pub fn score(
    snapshots: &[Snapshot],
    contents: &mut dyn Contents,
    comparator: &dyn Comparator,
    settings: &Settings,
) -> Result<Scores, Error> {
    check_settings(settings)?;
    let mut state = state::SortState::load(snapshots, settings.reveal_percent)?;
    // Loaded in identity order: put each snapshot where it was passed.
    adopt_given(&mut state, &(0..snapshots.len()).collect::<Vec<_>>());
    let counts = state.build_edges(contents, comparator, settings.window)?;
    Ok(Scores {
        snapshots: snapshots.len(),
        edge_score: state.edge_score().unwrap_or(0),
        interleaving_score: interleaving::Untangle::new(&state).score(),
        tau: kendall::tau(&state),
        comparisons: counts.comparisons,
        version_pairs: counts.version_pairs,
        signals: counts.signals,
        unreadable: counts.unreadable,
    })
}

fn check_settings(settings: &Settings) -> Result<(), Error> {
    if settings.nom_tries == 0 {
        return Err(Error::Settings("nom_tries must be at least 1".into()));
    }
    if settings.nom_tries > settings.max_tries {
        return Err(Error::Settings(format!(
            "nom_tries ({}) must not exceed max_tries ({})",
            settings.nom_tries, settings.max_tries
        )));
    }
    if settings.reveal_percent > 100 {
        return Err(Error::Settings(format!(
            "reveal_percent ({}) is a percentage",
            settings.reveal_percent
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
