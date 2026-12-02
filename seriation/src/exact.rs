// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The exact phase (spec 0516): containment arrows per pair of snapshots,
//! each component's cycles broken by UI, and an order that respects every
//! kept arrow, ties by the incoming order.

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BinaryHeap, HashMap, VecDeque};
use std::time::Instant;

use crate::minimum::{scc, Arrow, ExactMinima, Highs, LoopMinima, Minima};
use crate::state::SortState;
use crate::{
    Comparator, ComponentReport, Containment, Contents, Error, ExactReport, Outcome, Phase,
    PhaseReport, ProducerCounts, Rule, Settings, VersionId,
};

/// Run the phase from the current order. `hints`: Hints ran earlier in the
/// list, so its groups are fixed units (S3).
pub(crate) fn run(
    state: &mut SortState,
    contents: &mut dyn Contents,
    comparator: &dyn Comparator,
    settings: &Settings,
    hints: bool,
) -> Result<PhaseReport, Error> {
    let n = state.n();
    let Verdicts {
        pairs: verdicts,
        comparisons,
        signals,
        unreadable,
        removed_by_producers,
    } = verdicts(state, contents, comparator, settings)?;

    // The units (S3): each hint group one, when Hints ran; every other
    // snapshot one of its own. Members in the current order; a unit ranked
    // by its first member's position, never by a name.
    let mut unit_of = vec![usize::MAX; n];
    let mut units: Vec<Vec<u32>> = Vec::new();
    let mut blocks: BTreeMap<u64, usize> = BTreeMap::new();
    for pos in 0..n {
        let sid = state.sid_at[pos];
        let hint = state.snaps[sid as usize].hint.filter(|_| hints);
        let u = match hint {
            Some(h) => *blocks.entry(h).or_insert_with(|| {
                units.push(Vec::new());
                units.len() - 1
            }),
            None => {
                units.push(Vec::new());
                units.len() - 1
            }
        };
        units[u].push(sid);
        unit_of[sid as usize] = u;
    }
    let rank: Vec<u32> = units.iter().map(|m| state.pos_of[m[0] as usize]).collect();

    // Arrows between units (S2, S3): the snapshots' verdicts summed over the
    // members; an arrow when exactly one direction is non-zero.
    let mut report = ExactReport::default();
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
    let mut between: HashMap<(usize, usize), (u64, u64)> = HashMap::new();
    for (&(a, b), &(ab, ba)) in &verdicts {
        if ab > 0 && ba > 0 {
            report.pairs_both_ways += 1;
        }
        let (ua, ub) = (unit_of[a as usize], unit_of[b as usize]);
        if ua == ub {
            // Inside a block: its order stands; verdicts against it counted.
            let against = if state.pos_of[a as usize] < state.pos_of[b as usize] {
                ba
            } else {
                ab
            };
            report.block_verdicts_against += against;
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
    let mut arrows: Vec<Arrow> = Vec::new();
    let mut keys: Vec<_> = between.into_iter().collect();
    keys.sort_unstable_by_key(|&((a, b), _)| (rank[a], rank[b]));
    for ((a, b), (fwd, back)) in keys {
        match (fwd > 0, back > 0) {
            (true, false) => arrows.push(Arrow::new(a, b, fwd)),
            (false, true) => arrows.push(Arrow::new(b, a, back)),
            (true, true) => report.unit_pairs_both_ways += 1,
            (false, false) => {}
        }
    }
    report.arrows = arrows.len();
    // Hint order between consecutive blocks: fixed arrows (S3).
    let ordered_blocks: Vec<usize> = blocks.values().copied().collect();
    for pair in ordered_blocks.windows(2) {
        arrows.push(Arrow {
            from: pair[0],
            to: pair[1],
            support: 0,
            fixed: true,
        });
        report.fixed_arrows += 1;
    }

    // Each component with a cycle: UI (S4).
    let m = units.len();
    let mut kept = vec![true; arrows.len()];
    let comp = scc(m, &arrows, &kept);
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (u, &c) in comp.iter().enumerate() {
        members.entry(c).or_default().push(u);
    }
    let mut cyclic: Vec<Vec<usize>> = members.into_values().filter(|g| g.len() > 1).collect();
    cyclic.sort_unstable_by_key(|g| g.iter().map(|&u| rank[u]).min());
    let limit = settings.exact_limit;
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
        let found =
            LoopMinima::new(|| Highs::new(1)).minima(group.len(), &sub, settings.exact_cap, limit);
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
        report.dropped += drops.len();
        report.components.push(ComponentReport {
            snapshots: group.iter().map(|&u| units[u].len()).sum(),
            units: group.len(),
            arrows: sub.iter().filter(|a| !a.fixed).count(),
            outcome,
            rule,
            dropped: drops.len(),
            time,
        });
    }

    // The order (S5): a topological order of the units over the kept
    // arrows, the earliest-ranked ready unit first; each unit's members in
    // their order.
    let mut indegree = vec![0usize; m];
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); m];
    let mut touched = vec![false; m];
    for (k, a) in arrows.iter().enumerate() {
        if kept[k] {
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

    // What the arrows decided (S7): the unit pairs their closure orders.
    report.unit_pairs = (m as u64) * (m as u64).saturating_sub(1) / 2;
    report.unit_pairs_ordered = closure_pairs(m, &topo, &out);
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

/// The comparator's verdicts, per pair of snapshots, and phase 3's counts.
struct Verdicts {
    /// Per pair `(a, b)`, `a`'s sid below `b`'s: the files ordering `a`
    /// before `b`, and `b` before `a`.
    pairs: HashMap<(u32, u32), (u64, u64)>,
    comparisons: u64,
    signals: u64,
    unreadable: u64,
    /// With `separate_producers`: the pairs it kept apart whose verdicts
    /// would have made an arrow.
    removed_by_producers: u64,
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
    let mut verdicts: HashMap<(u32, u32), (u64, u64)> = HashMap::new();
    let mut separated: HashMap<(u32, u32), (u64, u64)> = HashMap::new();
    let (mut comparisons, mut signals) = (0u64, 0u64);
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
                let older_first = match comparator.compare(&bytes[&u.version], &bytes[&v.version]) {
                    Containment::FirstInSecond => true,
                    Containment::SecondInFirst => false,
                    Containment::Equal | Containment::Incomparable => continue,
                };
                let (a, b) = (u.sid.min(v.sid), u.sid.max(v.sid));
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
    Ok(Verdicts {
        pairs: verdicts,
        comparisons,
        signals,
        unreadable: comparator.unreadable() - unreadable_before,
        removed_by_producers,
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
/// topological order `topo`: bit sets, filled in reverse order.
fn closure_pairs(m: usize, topo: &[usize], out: &[Vec<usize>]) -> u64 {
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
    reach
        .iter()
        .map(|row| row.iter().map(|w| u64::from(w.count_ones())).sum::<u64>())
        .sum()
}
