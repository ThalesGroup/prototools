// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The exact phase (spec 0516): arrows per pair of snapshots, from
//! containment and from dominance (spec 0517), cycles broken by UI in two
//! stages, dominance first, and an order that respects every kept arrow,
//! ties by the incoming order.

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BinaryHeap, HashMap, VecDeque};
use std::time::Instant;

use crate::minimum::{scc, Arrow, ExactMinima, Highs, LoopMinima, Minima};
use crate::state::SortState;
use crate::{
    ArrowRecord, ArrowSource, ArrowStatus, Comparator, ComponentReport, Containment, Contents,
    DominanceCounts, Error, ExactReport, FileVerdict, Lopsided, Outcome, Phase, PhaseReport,
    ProducerCounts, Rule, Settings, Sources, VerdictRecord, VerdictScope, VersionId,
};

/// Run the phase from the current order. `hints`: Hints ran earlier in the
/// list, so its groups are fixed units (0516 S3).
pub(crate) fn run(
    state: &mut SortState,
    contents: &mut dyn Contents,
    comparator: &dyn Comparator,
    settings: &Settings,
    hints: bool,
) -> Result<PhaseReport, Error> {
    let n = state.n();
    let sources = settings.sources;
    let Verdicts {
        pairs: contained,
        comparisons,
        signals,
        unreadable,
        removed_by_producers,
        incomparable,
        list: verdict_list,
    } = if sources.containment {
        verdicts(state, contents, comparator, settings)?
    } else {
        Verdicts::default()
    };
    let mut report = ExactReport {
        incomparable,
        verdict_list,
        ..ExactReport::default()
    };
    let dominated = if sources.deps || sources.pins {
        let (pairs, counts) = dominance_verdicts(state, sources);
        report.dominance = Some(counts);
        pairs
    } else {
        HashMap::new()
    };

    // The units (0516 S3): each hint group one, when Hints ran; every
    // other snapshot one of its own. Members in the current order; a unit
    // ranked by its first member's position, never by a name.
    let mut unit_of = vec![usize::MAX; n];
    let mut units: Vec<Vec<u32>> = Vec::new();
    let mut unit_hint: Vec<Option<u64>> = Vec::new();
    let mut blocks: BTreeMap<u64, usize> = BTreeMap::new();
    for pos in 0..n {
        let sid = state.sid_at[pos];
        let hint = state.snaps[sid as usize].hint.filter(|_| hints);
        let u = match hint {
            Some(h) => *blocks.entry(h).or_insert_with(|| {
                units.push(Vec::new());
                unit_hint.push(Some(h));
                units.len() - 1
            }),
            None => {
                units.push(Vec::new());
                unit_hint.push(None);
                units.len() - 1
            }
        };
        units[u].push(sid);
        unit_of[sid as usize] = u;
    }
    let rank: Vec<u32> = units.iter().map(|m| state.pos_of[m[0] as usize]).collect();
    if settings.separate_producers {
        report.producers = Some(ProducerCounts {
            arrows_removed: removed_by_producers,
            snapshots_without: state
                .snaps
                .iter()
                .filter(|s| s.producers.is_empty())
                .count(),
        });
    }

    // Each source's arrows between units: the snapshots' verdicts summed
    // over the members, an arrow when exactly one direction is non-zero.
    let mut against = 0u64;
    let contain = unit_arrows(&contained, &unit_of, &state.pos_of, &rank, &mut against);
    let contain_arrows = contain.arrows;
    report.pairs_both_ways = contain.snap_both;
    report.unit_pairs_both_ways = contain.unit_both;
    report.lopsided = contain.lopsided;
    report.lopsided_units = contain.lopsided_units;
    report.arrows = contain_arrows.len();
    let dom = unit_arrows(&dominated, &unit_of, &state.pos_of, &rank, &mut against);
    let (dom_arrows, dom_both) = (dom.arrows, dom.unit_both);
    if let Some(d) = report.dominance.as_mut() {
        d.lopsided = dom.lopsided;
        d.lopsided_units = dom.lopsided_units;
    }
    report.block_verdicts_against = against;
    // Hint order between consecutive blocks: fixed in both stages (0517 S6).
    let ordered_blocks: Vec<usize> = blocks.values().copied().collect();
    let hint_arrows: Vec<Arrow> = ordered_blocks
        .windows(2)
        .map(|pair| Arrow {
            from: pair[0],
            to: pair[1],
            support: 0,
            fixed: true,
        })
        .collect();
    report.fixed_arrows = hint_arrows.len();
    let m = units.len();

    // Stage 1 (0517 S6): the dominance arrows alone, with hint order.
    let mut stage1: Vec<Arrow> = dom_arrows.clone();
    stage1.extend(hint_arrows.iter().copied());
    let kept1 = break_cycles(m, &stage1, &rank, &units, settings, 1, &mut report);
    let fixed_dom: Vec<Arrow> = (0..dom_arrows.len())
        .filter(|&k| kept1[k])
        .map(|k| Arrow {
            fixed: true,
            ..dom_arrows[k]
        })
        .collect();
    if let Some(d) = report.dominance.as_mut() {
        d.built = dom_arrows.len();
        d.unit_pairs_both_ways = dom_both;
        d.dropped = dom_arrows.len() - fixed_dom.len();
        d.dropped_against_hints = (0..dom_arrows.len())
            .filter(|&k| !kept1[k])
            .filter(
                |&k| match (unit_hint[dom_arrows[k].from], unit_hint[dom_arrows[k].to]) {
                    (Some(a), Some(b)) => a > b,
                    _ => false,
                },
            )
            .count();
        for a in &dom_arrows {
            d.by_support[support_class(a.support)] += 1;
        }
    }

    // Stage 2: the surviving dominance arrows fixed, the containment arrows
    // added with their files. One agreeing with a surviving dominance arrow
    // is redundant; one contradicting it closes a 2-cycle and drops.
    let fixed_pairs: HashMap<(usize, usize), u64> = fixed_dom
        .iter()
        .map(|a| ((a.from, a.to), a.support))
        .collect();
    let mut stage2: Vec<Arrow> = fixed_dom.clone();
    stage2.extend(hint_arrows.iter().copied());
    let first_contain = stage2.len();
    for a in &contain_arrows {
        if let Some(d) = report.dominance.as_mut() {
            if fixed_pairs.contains_key(&(a.from, a.to)) {
                d.agree += 1;
                continue;
            }
            if let Some(&s) = fixed_pairs.get(&(a.to, a.from)) {
                d.contradict += 1;
                let class = support_class(s);
                d.contradictions_by_support[class] += 1;
                d.files_overruled_by_support[class] += a.support;
            }
        }
        stage2.push(*a);
    }
    if let Some(d) = report.dominance.as_mut() {
        d.only_dominance = fixed_dom.len() - d.agree;
    }
    let kept2 = break_cycles(m, &stage2, &rank, &units, settings, 2, &mut report);
    report.dropped = (first_contain..stage2.len()).filter(|&k| !kept2[k]).count();
    // Arrows against the incoming order (S15): built, and kept; those
    // between units of one build time apart, on a tie (S16). A unit's
    // build time is its first member's, the one that ranks it.
    let unit_time: Vec<i64> = units
        .iter()
        .map(|m| state.snaps[m[0] as usize].build_time)
        .collect();
    let on_tie = |a: &Arrow| unit_time[a.from] == unit_time[a.to];
    let backwards = |a: &Arrow| rank[a.from] > rank[a.to];
    let staged_kept: HashMap<(usize, usize), bool> = (first_contain..stage2.len())
        .map(|k| ((stage2[k].from, stage2[k].to), kept2[k]))
        .collect();
    for a in &contain_arrows {
        // Kept: in stage 2 and kept there, or redundant beside a kept
        // dominance arrow.
        let kept = staged_kept.get(&(a.from, a.to)).copied().unwrap_or(true);
        report.against.add(on_tie(a), backwards(a), kept);
    }
    if let Some(d) = report.dominance.as_mut() {
        for (k, a) in dom_arrows.iter().enumerate() {
            d.against.add(on_tie(a), backwards(a), kept1[k]);
        }
    }
    if settings.exact_arrows {
        let fates = Fates {
            dom: &dom_arrows,
            kept1: &kept1,
            hints: &hint_arrows,
            contain: &contain_arrows,
            fixed: &fixed_pairs,
            staged: &stage2[first_contain..],
            kept2: &kept2[first_contain..],
        };
        report.arrow_list = arrow_list(state, &units, &fates);
    }

    // The order (0516 S5): a topological order of the units over the kept
    // arrows, the earliest-ranked ready unit first; each unit's members in
    // their order.
    let mut indegree = vec![0usize; m];
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); m];
    let mut touched = vec![false; m];
    for (k, a) in stage2.iter().enumerate() {
        if kept2[k] {
            indegree[a.to] += 1;
            out[a.from].push(a.to);
            touched[a.from] = true;
            touched[a.to] = true;
        }
    }
    let mut ready: BinaryHeap<Reverse<(u32, usize)>> = (0..m)
        .filter(|&u| indegree[u] == 0)
        .map(|u| Reverse((rank[u], u)))
        .collect();
    let mut topo = Vec::with_capacity(m);
    while let Some(Reverse((_, u))) = ready.pop() {
        topo.push(u);
        for &v in &out[u] {
            indegree[v] -= 1;
            if indegree[v] == 0 {
                ready.push(Reverse((rank[v], v)));
            }
        }
    }
    assert_eq!(topo.len(), m, "the kept arrows leave no cycle");
    let sid_at: Vec<u32> = topo
        .iter()
        .flat_map(|&u| units[u].iter().copied())
        .collect();
    let moves = sid_at
        .iter()
        .enumerate()
        .filter(|&(pos, &sid)| state.sid_at[pos] != sid)
        .count();

    // What the arrows decided (0516 S7): the unit pairs their closure
    // orders.
    report.unit_pairs = (m as u64) * (m as u64).saturating_sub(1) / 2;
    (
        report.unit_pairs_ordered,
        report.unit_pairs_ordered_against,
        report.unit_pairs_ordered_on_tie,
    ) = closure_pairs(m, &topo, &out, &rank, &unit_time);
    report.placed_by_arrow = vec![false; n];
    for sid in 0..n {
        report.placed_by_arrow[state.snaps[sid].index] = touched[unit_of[sid]];
    }

    state.adopt_order(&sid_at);
    let mut phase = state.report(Phase::Exact, false, moves);
    phase.comparisons = comparisons;
    phase.signals = signals;
    phase.unreadable = unreadable;
    phase.exact = Some(report);
    Ok(phase)
}

/// The arrows the phase built, and what each stage did with them.
struct Fates<'a> {
    /// The dominance arrows, and which stage 1 kept.
    dom: &'a [Arrow],
    kept1: &'a [bool],
    /// Hint order's fixed arrows.
    hints: &'a [Arrow],
    /// The containment arrows; the surviving dominance arrows' pairs.
    contain: &'a [Arrow],
    fixed: &'a HashMap<(usize, usize), u64>,
    /// The containment arrows that entered stage 2, in order, and which it
    /// kept.
    staged: &'a [Arrow],
    kept2: &'a [bool],
}

/// Every arrow as built, with its fate (spec 0517 S14).
fn arrow_list(state: &SortState, units: &[Vec<u32>], f: &Fates) -> Vec<ArrowRecord> {
    let Fates {
        dom,
        kept1,
        hints,
        contain,
        fixed,
        staged,
        kept2,
    } = *f;
    let members = |u: usize| -> Vec<usize> {
        units[u]
            .iter()
            .map(|&sid| state.snaps[sid as usize].index)
            .collect()
    };
    let dom_pairs: HashMap<(usize, usize), ()> = dom.iter().map(|a| ((a.from, a.to), ())).collect();
    let contain_pairs: HashMap<(usize, usize), ()> =
        contain.iter().map(|a| ((a.from, a.to), ())).collect();
    let survived: HashMap<(usize, usize), bool> = staged
        .iter()
        .zip(kept2)
        .map(|(a, &k)| ((a.from, a.to), k))
        .collect();
    let mut out = Vec::new();
    for (k, a) in dom.iter().enumerate() {
        out.push(ArrowRecord {
            from: members(a.from),
            to: members(a.to),
            source: ArrowSource::Dominance,
            support: a.support,
            status: if kept1[k] {
                ArrowStatus::Kept
            } else {
                ArrowStatus::Dropped(1)
            },
            contradicted: contain_pairs.contains_key(&(a.to, a.from)),
        });
    }
    for a in hints {
        out.push(ArrowRecord {
            from: members(a.from),
            to: members(a.to),
            source: ArrowSource::Hint,
            support: 0,
            status: ArrowStatus::Kept,
            contradicted: false,
        });
    }
    for a in contain {
        let status = if fixed.contains_key(&(a.from, a.to)) {
            ArrowStatus::Redundant
        } else if survived.get(&(a.from, a.to)) == Some(&true) {
            ArrowStatus::Kept
        } else {
            ArrowStatus::Dropped(2)
        };
        out.push(ArrowRecord {
            from: members(a.from),
            to: members(a.to),
            source: ArrowSource::Containment,
            support: a.support,
            status,
            contradicted: dom_pairs.contains_key(&(a.to, a.from)),
        });
    }
    out
}

/// 0517 S9's classes of a dominance arrow's support: 1, 2 to 4, 5 and more.
fn support_class(support: u64) -> usize {
    match support {
        0 | 1 => 0,
        2..=4 => 1,
        _ => 2,
    }
}

/// One source's arrows between units, and its pairs both ways.
#[derive(Default)]
struct SourceArrows {
    arrows: Vec<Arrow>,
    /// Pairs both ways, of units and of snapshots, and how lopsided.
    unit_both: u64,
    snap_both: u64,
    lopsided: Lopsided,
    lopsided_units: Lopsided,
}

/// One source's arrows between units, from its verdicts per pair of
/// snapshots: summed over the units' members, an arrow when exactly one
/// direction is non-zero, ordered by the units' ranks. Verdicts inside a
/// unit are added to `against` when they run against its order.
fn unit_arrows(
    verdicts: &PairVerdicts,
    unit_of: &[usize],
    pos_of: &[u32],
    rank: &[u32],
    against: &mut u64,
) -> SourceArrows {
    let mut out = SourceArrows::default();
    let mut between: HashMap<(usize, usize), (u64, u64)> = HashMap::new();
    for (&(a, b), &(ab, ba)) in verdicts {
        if ab > 0 && ba > 0 {
            out.snap_both += 1;
            out.lopsided.add(ab, ba);
        }
        let (ua, ub) = (unit_of[a as usize], unit_of[b as usize]);
        if ua == ub {
            *against += if pos_of[a as usize] < pos_of[b as usize] {
                ba
            } else {
                ab
            };
            continue;
        }
        let (key, fwd, back) = if ua < ub {
            ((ua, ub), ab, ba)
        } else {
            ((ub, ua), ba, ab)
        };
        let e = between.entry(key).or_default();
        e.0 += fwd;
        e.1 += back;
    }
    let mut keys: Vec<_> = between.into_iter().collect();
    keys.sort_unstable_by_key(|&((a, b), _)| (rank[a], rank[b]));
    for ((a, b), (fwd, back)) in keys {
        match (fwd > 0, back > 0) {
            (true, false) => out.arrows.push(Arrow::new(a, b, fwd)),
            (false, true) => out.arrows.push(Arrow::new(b, a, back)),
            (true, true) => {
                out.unit_both += 1;
                out.lopsided_units.add(fwd, back);
            }
            (false, false) => {}
        }
    }
    out
}

/// UI (0516 S4) on each component with a cycle of `arrows` over `m` units:
/// the union of the minimum sets when the exact search finds them all,
/// I's drops otherwise. Returns which arrows are kept; each component and
/// its time go in the report, under `stage`.
fn break_cycles(
    m: usize,
    arrows: &[Arrow],
    rank: &[u32],
    units: &[Vec<u32>],
    settings: &Settings,
    stage: u8,
    report: &mut ExactReport,
) -> Vec<bool> {
    let mut kept = vec![true; arrows.len()];
    let comp = scc(m, arrows, &kept);
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (u, &c) in comp.iter().enumerate() {
        members.entry(c).or_default().push(u);
    }
    let mut cyclic: Vec<Vec<usize>> = members.into_values().filter(|g| g.len() > 1).collect();
    cyclic.sort_unstable_by_key(|g| g.iter().map(|&u| rank[u]).min());
    for group in cyclic {
        let local: HashMap<usize, usize> = group.iter().enumerate().map(|(i, &u)| (u, i)).collect();
        let inside: Vec<usize> = (0..arrows.len())
            .filter(|&k| local.contains_key(&arrows[k].from) && local.contains_key(&arrows[k].to))
            .collect();
        let sub: Vec<Arrow> = inside
            .iter()
            .map(|&k| Arrow {
                from: local[&arrows[k].from],
                to: local[&arrows[k].to],
                ..arrows[k]
            })
            .collect();
        let sub_rank: Vec<u32> = group.iter().map(|&u| rank[u]).collect();
        let t = Instant::now();
        let found = LoopMinima::new(|| Highs::new(1)).minima(
            group.len(),
            &sub,
            settings.exact_cap,
            settings.exact_limit,
        );
        let (outcome, drops) = match found {
            Minima::All { sets, .. } => {
                let mut union: Vec<usize> = sets.into_iter().flatten().collect();
                union.sort_unstable();
                union.dedup();
                (Outcome::All, union)
            }
            Minima::OverCap { .. } => (Outcome::OverCap, put_back_rule(&sub, &sub_rank)),
            Minima::Partial { .. } => (Outcome::Partial, put_back_rule(&sub, &sub_rank)),
            Minima::OutOfTime { .. } => (Outcome::OutOfTime, put_back_rule(&sub, &sub_rank)),
        };
        let time = t.elapsed();
        report.exact_time += time;
        report.exact_time_by_stage[usize::from(stage - 1)] += time;
        let rule = if outcome == Outcome::All {
            Rule::U
        } else {
            Rule::I
        };
        match outcome {
            Outcome::All => report.all += 1,
            Outcome::OverCap => report.over_cap += 1,
            Outcome::Partial => report.partial += 1,
            Outcome::OutOfTime => report.out_of_time += 1,
        }
        for &k in &drops {
            kept[inside[k]] = false;
        }
        report.components.push(ComponentReport {
            stage,
            snapshots: group.iter().map(|&u| units[u].len()).sum(),
            units: group.len(),
            arrows: sub.iter().filter(|a| !a.fixed).count(),
            outcome,
            rule,
            dropped: drops.len(),
            time,
        });
    }
    kept
}

/// Dominance verdicts per pair of snapshots (0517 S3), over the selected
/// sources' states: `(a, b)`, `a`'s sid below `b`'s, with the modules newer
/// in `b` and those newer in `a`. A module the two sources give one
/// snapshot at different ranks is left out (S8). Also the counts the report
/// gives before the arrows exist.
fn dominance_verdicts(state: &SortState, sources: Sources) -> (PairVerdicts, DominanceCounts) {
    let mut counts = DominanceCounts::default();
    let maps: Vec<Vec<(u32, u32)>> = state
        .snaps
        .iter()
        .map(|s| {
            let pick = |on: bool, v: &Vec<(u32, u32)>| if on { v.clone() } else { Vec::new() };
            let (deps, pins) = (
                pick(sources.deps, &s.states.deps),
                pick(sources.pins, &s.states.pins),
            );
            let mut merged: BTreeMap<u32, Option<u32>> = BTreeMap::new();
            for (module, rank) in deps.into_iter().chain(pins) {
                match merged.entry(module) {
                    std::collections::btree_map::Entry::Vacant(e) => {
                        e.insert(Some(rank));
                    }
                    std::collections::btree_map::Entry::Occupied(mut e) => {
                        if *e.get() != Some(rank) && e.get().is_some() {
                            counts.left_out_between_sources += 1;
                            e.insert(None);
                        }
                    }
                }
            }
            merged
                .into_iter()
                .filter_map(|(m, r)| Some((m, r?)))
                .collect()
        })
        .collect();
    counts.snapshots_without_modules = maps.iter().filter(|m| m.is_empty()).count();
    let mut verdicts = HashMap::new();
    for a in 0..maps.len() {
        for b in a + 1..maps.len() {
            let (x, y) = (&maps[a], &maps[b]);
            let (mut a_older, mut b_older) = (0u64, 0u64);
            let (mut i, mut j) = (0, 0);
            while i < x.len() && j < y.len() {
                match x[i].0.cmp(&y[j].0) {
                    std::cmp::Ordering::Less => i += 1,
                    std::cmp::Ordering::Greater => j += 1,
                    std::cmp::Ordering::Equal => {
                        match x[i].1.cmp(&y[j].1) {
                            std::cmp::Ordering::Less => a_older += 1,
                            std::cmp::Ordering::Greater => b_older += 1,
                            std::cmp::Ordering::Equal => {}
                        }
                        i += 1;
                        j += 1;
                    }
                }
            }
            if a_older == 0 && b_older == 0 {
                continue;
            }
            // Within a producer only (S18): none between two known,
            // different producers; those that would have ordered the pair
            // counted (S20).
            let (pa, pb) = (
                &state.snaps[a].states.producers,
                &state.snaps[b].states.producers,
            );
            if !pa.is_empty() && !pb.is_empty() && !pa.iter().any(|p| pb.contains(p)) {
                if a_older == 0 || b_older == 0 {
                    counts.between_producers += 1;
                }
                continue;
            }
            if a_older > 0 && b_older > 0 {
                counts.pairs_both_ways += 1;
            }
            verdicts.insert((a as u32, b as u32), (a_older, b_older));
        }
    }
    (verdicts, counts)
}

/// Verdicts per pair of snapshots `(a, b)`, `a`'s sid below `b`'s: the
/// evidence for `a` before `b`, and for `b` before `a`.
type PairVerdicts = HashMap<(u32, u32), (u64, u64)>;

/// The comparator's verdicts, per pair of snapshots, and phase 3's counts.
#[derive(Default)]
struct Verdicts {
    /// Per pair `(a, b)`, `a`'s sid below `b`'s: the files ordering `a`
    /// before `b`, and `b` before `a`.
    pairs: PairVerdicts,
    comparisons: u64,
    signals: u64,
    unreadable: u64,
    /// With `separate_producers`: the pairs it kept apart whose verdicts
    /// would have made an arrow.
    removed_by_producers: u64,
    /// Comparisons whose versions neither extends the other (S15).
    incomparable: u64,
    /// With `exact_verdicts`: the verdicts per file (spec 0518).
    list: Vec<VerdictRecord>,
}

/// One comparison kept for spec 0518's list: sids `a < b`, the file's
/// internal index, the verdict. 16 bytes, one per comparison kept.
type Kept = (u32, u32, u32, FileVerdict);

/// The pairs whose comparisons are kept (spec 0518): every pair, to be
/// filtered to those both ways at the end, or the named ones alone.
enum Keep {
    BothWays,
    Pairs(std::collections::HashSet<(u32, u32)>),
}

impl Keep {
    fn of(state: &SortState, scope: &VerdictScope) -> Result<Self, Error> {
        Ok(match scope {
            VerdictScope::BothWays => Keep::BothWays,
            VerdictScope::Pairs(pairs) => {
                let mut sid_of = vec![u32::MAX; state.n()];
                for (sid, snap) in state.snaps.iter().enumerate() {
                    if let Some(slot) = sid_of.get_mut(snap.index) {
                        *slot = sid as u32;
                    }
                }
                let mut set = std::collections::HashSet::new();
                for &(x, y) in pairs {
                    let sid = |i: usize| match sid_of.get(i) {
                        Some(&s) if s != u32::MAX => Ok(s),
                        _ => Err(Error::Settings(format!("exact_verdicts: no snapshot {i}"))),
                    };
                    let (x, y) = (sid(x)?, sid(y)?);
                    if x != y {
                        set.insert((x.min(y), x.max(y)));
                    }
                }
                Keep::Pairs(set)
            }
        })
    }

    fn wants(&self, a: u32, b: u32) -> bool {
        match self {
            Keep::BothWays => true,
            Keep::Pairs(set) => set.contains(&(a, b)),
        }
    }
}

/// Spec 0518's list from the comparisons kept: with `BothWays`, only the
/// pairs with an `AFirst` and a `BFirst` file; by pair, then file.
fn verdict_list(state: &SortState, keep: &Keep, mut kept: Vec<Kept>) -> Vec<VerdictRecord> {
    if let Keep::BothWays = keep {
        let mut sides: HashMap<(u32, u32), (bool, bool)> = HashMap::new();
        for &(a, b, _, v) in &kept {
            let e = sides.entry((a, b)).or_default();
            match v {
                FileVerdict::AFirst => e.0 = true,
                FileVerdict::BFirst => e.1 = true,
                FileVerdict::Incomparable => {}
            }
        }
        kept.retain(|&(a, b, _, _)| sides[&(a, b)] == (true, true));
    }
    kept.sort_unstable_by_key(|&(a, b, f, _)| (a, b, f));
    kept.into_iter()
        .map(|(a, b, f, verdict)| VerdictRecord {
            a: state.snaps[a as usize].index,
            b: state.snaps[b as usize].index,
            file: state.file_ids[f as usize],
            verdict,
        })
        .collect()
}

/// S2's verdicts: instances within the window, different versions only;
/// with `separate_producers`, none between snapshots of disjoint non-empty
/// producer sets.
fn verdicts(
    state: &SortState,
    contents: &mut dyn Contents,
    comparator: &dyn Comparator,
    settings: &Settings,
) -> Result<Verdicts, Error> {
    let window = settings.window.as_secs();
    let separate = |a: u32, b: u32| {
        let (pa, pb) = (
            &state.snaps[a as usize].producers,
            &state.snaps[b as usize].producers,
        );
        settings.separate_producers
            && !pa.is_empty()
            && !pb.is_empty()
            && !pa.iter().any(|p| pb.contains(p))
    };
    let keep = match &settings.exact_verdicts {
        Some(scope) => Some(Keep::of(state, scope)?),
        None => None,
    };
    let mut kept: Vec<Kept> = Vec::new();
    let mut verdicts: PairVerdicts = HashMap::new();
    let mut separated: PairVerdicts = HashMap::new();
    let (mut comparisons, mut signals, mut incomparable) = (0u64, 0u64, 0u64);
    let unreadable_before = comparator.unreadable();
    for (fid, file) in state.files.iter().enumerate() {
        let instances = &file.instances;
        if instances.len() < 2 {
            continue;
        }
        let mut bytes: HashMap<VersionId, Vec<u8>> = HashMap::new();
        for (i, u) in instances.iter().enumerate() {
            for v in &instances[i + 1..] {
                if u.version == v.version {
                    continue;
                }
                // A pair P separates is still compared, so the arrows it
                // removes can be counted (S7); its verdicts go apart.
                let apart = separate(u.sid, v.sid);
                let (tu, tv) = (
                    state.snaps[u.sid as usize].build_time,
                    state.snaps[v.sid as usize].build_time,
                );
                if tu.abs_diff(tv) > window {
                    continue;
                }
                for version in [u.version, v.version] {
                    if let Entry::Vacant(slot) = bytes.entry(version) {
                        slot.insert(
                            contents
                                .fetch(state.file_ids[fid], version)
                                .map_err(Error::Contents)?,
                        );
                    }
                }
                comparisons += 1;
                let (a, b) = (u.sid.min(v.sid), u.sid.max(v.sid));
                let older_first = match comparator.compare(&bytes[&u.version], &bytes[&v.version]) {
                    Containment::FirstInSecond => Some(true),
                    Containment::SecondInFirst => Some(false),
                    Containment::Equal => continue,
                    Containment::Incomparable => {
                        incomparable += 1;
                        None
                    }
                };
                if keep.as_ref().is_some_and(|k| k.wants(a, b)) {
                    let verdict = match older_first {
                        Some(o) if o == (u.sid == a) => FileVerdict::AFirst,
                        Some(_) => FileVerdict::BFirst,
                        None => FileVerdict::Incomparable,
                    };
                    kept.push((a, b, fid as u32, verdict));
                }
                let Some(older_first) = older_first else {
                    continue;
                };
                let e = if apart {
                    separated.entry((a, b)).or_default()
                } else {
                    signals += 1;
                    verdicts.entry((a, b)).or_default()
                };
                // `a` before `b` when the older instance is `a`'s.
                if older_first == (u.sid == a) {
                    e.0 += 1;
                } else {
                    e.1 += 1;
                }
            }
        }
        comparator.end_file();
    }
    let removed_by_producers = separated
        .values()
        .filter(|&&(ab, ba)| (ab > 0) != (ba > 0))
        .count() as u64;
    let list = match &keep {
        Some(keep) => verdict_list(state, keep, kept),
        None => Vec::new(),
    };
    Ok(Verdicts {
        pairs: verdicts,
        comparisons,
        signals,
        unreadable: comparator.unreadable() - unreadable_before,
        removed_by_producers,
        incomparable,
        list,
    })
}

/// I (S4): G, the weakest droppable arrow of each component with a cycle
/// dropped until none is left; then each dropped arrow put back, heaviest
/// first, when it makes no cycle. Ties by the ranks of the arrow's tail,
/// then head: positions, never names. Returns the arrows still dropped.
pub(crate) fn put_back_rule(arrows: &[Arrow], rank: &[u32]) -> Vec<usize> {
    let n = rank.len();
    let mut kept = vec![true; arrows.len()];
    let mut dropped = Vec::new();
    loop {
        let comp = scc(n, arrows, &kept);
        let mut weakest: BTreeMap<usize, usize> = BTreeMap::new();
        for (k, a) in arrows.iter().enumerate() {
            if !kept[k] || a.fixed || comp[a.from] != comp[a.to] {
                continue;
            }
            let key = |k: usize| (arrows[k].support, rank[arrows[k].from], rank[arrows[k].to]);
            weakest
                .entry(comp[a.from])
                .and_modify(|w| {
                    if key(k) < key(*w) {
                        *w = k;
                    }
                })
                .or_insert(k);
        }
        if weakest.is_empty() {
            break;
        }
        for k in weakest.into_values() {
            kept[k] = false;
            dropped.push(k);
        }
    }
    dropped.sort_by_key(|&k| {
        (
            Reverse(arrows[k].support),
            rank[arrows[k].from],
            rank[arrows[k].to],
        )
    });
    let mut still = Vec::new();
    for k in dropped {
        if reaches(n, arrows, &kept, arrows[k].to, arrows[k].from) {
            still.push(k);
        } else {
            kept[k] = true;
        }
    }
    still.sort_unstable();
    still
}

/// Whether `to` is reachable from `from` over the kept arrows.
fn reaches(n: usize, arrows: &[Arrow], kept: &[bool], from: usize, to: usize) -> bool {
    let mut out = vec![Vec::new(); n];
    for (k, a) in arrows.iter().enumerate() {
        if kept[k] {
            out[a.from].push(a.to);
        }
    }
    let mut seen = vec![false; n];
    seen[from] = true;
    let mut queue = VecDeque::from([from]);
    while let Some(x) = queue.pop_front() {
        if x == to {
            return true;
        }
        for &y in &out[x] {
            if !seen[y] {
                seen[y] = true;
                queue.push_back(y);
            }
        }
    }
    false
}

/// The pairs of units ordered by the transitive closure of `out`, a DAG in
/// topological order `topo` (bit sets, filled in reverse order); of those,
/// the pairs of two units of one build time (S16), and among the others,
/// those the incoming ranks have the other way (S15).
fn closure_pairs(
    m: usize,
    topo: &[usize],
    out: &[Vec<usize>],
    rank: &[u32],
    time: &[i64],
) -> (u64, u64, u64) {
    let words = m.div_ceil(64);
    let mut reach = vec![vec![0u64; words]; m];
    for &u in topo.iter().rev() {
        let mut row = vec![0u64; words];
        for &v in &out[u] {
            row[v / 64] |= 1 << (v % 64);
            for (w, r) in row.iter_mut().zip(&reach[v]) {
                *w |= r;
            }
        }
        reach[u] = row;
    }
    let ordered = reach
        .iter()
        .map(|row| row.iter().map(|w| u64::from(w.count_ones())).sum::<u64>())
        .sum();
    // Those the incoming order has the other way (S15): u before v by the
    // arrows, v before u by the ranks.
    let (mut against, mut on_tie) = (0, 0);
    for (u, row) in reach.iter().enumerate() {
        for (w, &bits) in row.iter().enumerate() {
            let mut bits = bits;
            while bits != 0 {
                let v = w * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if time[v] == time[u] {
                    on_tie += 1;
                } else if rank[v] < rank[u] {
                    against += 1;
                }
            }
        }
    }
    (ordered, against, on_tie)
}
