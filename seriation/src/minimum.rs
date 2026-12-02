// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The exact minimum for the cycle rules (spec 0515): every minimum set of
//! arrows whose removal leaves a strongly connected component acyclic, by
//! total support, up to a cap, within a time limit.
//!
//! A minimum weighted feedback arc set, NP-hard, computed as a hitting set
//! over the component's cycles: solve over the cycles known so far, add the
//! cycles the solution leaves (in batches), solve again until none is left;
//! then exclude each minimum set found and solve again for the next.
//!
//! The exact phase (spec 0516) calls it; it is not a stable interface until
//! a spec adopts a rule over it. Callers depend on [`ExactMinima`];
//! [`HittingSet`] is the inner trait of the loop-based [`LoopMinima`].
//! Sets are of droppable arrows only: a fixed arrow is never in one.

use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};

/// One arrow of a component: `from` asserted before `to`, resting on
/// `support` files. Snapshots are numbered from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrow {
    pub from: usize,
    pub to: usize,
    /// At least 1 for a droppable arrow (S1's precondition); not read for a
    /// fixed one.
    pub support: u64,
    /// Never dropped (spec 0516 S3: hint order). No cycle may be made of
    /// fixed arrows only.
    pub fixed: bool,
}

impl Arrow {
    /// A droppable arrow.
    pub fn new(from: usize, to: usize, support: u64) -> Self {
        Arrow {
            from,
            to,
            support,
            fixed: false,
        }
    }
}

/// What the search found. Sets are arrow indices, ascending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Minima {
    /// Every minimum set, with their common weight.
    All { weight: u64, sets: Vec<Vec<usize>> },
    /// More than the cap: the first `cap + 1` found.
    OverCap { weight: u64, sets: Vec<Vec<usize>> },
    /// The minimum weight proven, and these sets minimum, but the deadline
    /// passed before every one was found.
    Partial { weight: u64, sets: Vec<Vec<usize>> },
    /// The minimum weight not proven. `bound` is a lower bound on it: the
    /// larger of the last finished round's optimum and the bound the round
    /// cut off had proven. There is no best set to give: a round covers only
    /// the cycles known so far, so its solution may still leave a cycle
    /// (spec 0515 N2).
    OutOfTime { bound: u64 },
}

/// The deadline passed, with the lower bound proven so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutOfTime {
    pub bound: u64,
}

/// The outer trait: one component in, its minima out. A solver with lazy
/// constraints or its own enumeration implements it directly.
pub trait ExactMinima {
    fn minima(&mut self, n: usize, arrows: &[Arrow], cap: usize, limit: Duration) -> Minima;
}

/// The inner trait of [`LoopMinima`]: a 0/1 hitting set.
///
/// Contract across calls: one value serves one component. Between calls,
/// `cycles` and `nogoods` only grow, by appending, and `bound` never
/// increases, so that an implementation may add rows instead of rebuilding.
pub trait HittingSet {
    /// The cheapest set of arrows of total support at most `bound` that
    /// meets every cycle and contains no nogood whole: `Ok(None)` when there
    /// is none, `Err(OutOfTime)` when `deadline` passes first.
    fn solve(
        &mut self,
        support: &[u64],
        cycles: &[Vec<usize>],
        nogoods: &[Vec<usize>],
        bound: u64,
        deadline: Instant,
    ) -> Result<Option<(u64, Vec<usize>)>, OutOfTime>;
}

/// Cycles added per round at most: each costs a search over the arrows.
pub const BATCH: usize = 500;

/// The batched cycle search and the loop above, over a solver made fresh
/// for each component.
pub struct LoopMinima<F> {
    make: F,
}

impl<S: HittingSet, F: FnMut() -> S> LoopMinima<F> {
    pub fn new(make: F) -> Self {
        LoopMinima { make }
    }
}

impl<S: HittingSet, F: FnMut() -> S> ExactMinima for LoopMinima<F> {
    fn minima(&mut self, n: usize, arrows: &[Arrow], cap: usize, limit: Duration) -> Minima {
        assert!(
            arrows.iter().all(|a| a.fixed || a.support >= 1),
            "every droppable support is at least 1 (spec 0515 S1)"
        );
        let deadline = Instant::now() + limit;
        let mut solver = (self.make)();
        // The solver sees the droppable arrows only, numbered apart.
        let droppable: Vec<usize> = (0..arrows.len()).filter(|&k| !arrows[k].fixed).collect();
        let mut local = vec![usize::MAX; arrows.len()];
        for (i, &k) in droppable.iter().enumerate() {
            local[k] = i;
        }
        let to_local = |cycles: Vec<Vec<usize>>| -> Vec<Vec<usize>> {
            cycles
                .into_iter()
                .map(|c| {
                    let c: Vec<usize> = c
                        .into_iter()
                        .filter(|&k| !arrows[k].fixed)
                        .map(|k| local[k])
                        .collect();
                    assert!(!c.is_empty(), "a cycle of fixed arrows only (spec 0516 S3)");
                    c
                })
                .collect()
        };
        let to_global =
            |set: Vec<usize>| -> Vec<usize> { set.into_iter().map(|i| droppable[i]).collect() };
        let support: Vec<u64> = droppable.iter().map(|&k| arrows[k].support).collect();
        let total: u64 = support.iter().sum();
        let mut cycles = match cycle_batch(n, arrows, &vec![true; arrows.len()], deadline) {
            Ok(c) => to_local(c),
            Err(e) => return Minima::OutOfTime { bound: e.bound },
        };
        if cycles.is_empty() {
            return Minima::All {
                weight: 0,
                sets: vec![Vec::new()],
            };
        }
        // Phase 1: the minimum weight. Each round's optimum is a lower bound:
        // it covers only some of the cycles.
        let mut lower = 0;
        let (weight, first) = loop {
            if Instant::now() >= deadline {
                return Minima::OutOfTime { bound: lower };
            }
            let (cost, set) = match solver.solve(&support, &cycles, &[], total, deadline) {
                Err(e) => {
                    return Minima::OutOfTime {
                        bound: lower.max(e.bound),
                    }
                }
                Ok(Some(found)) => found,
                Ok(None) => unreachable!("dropping every arrow meets every cycle"),
            };
            lower = lower.max(cost);
            let dropped = to_global(set.clone());
            match cycle_batch(n, arrows, &kept_without(arrows.len(), &dropped), deadline) {
                Err(_) => return Minima::OutOfTime { bound: lower },
                Ok(more) if more.is_empty() => break (cost, set),
                Ok(more) => cycles.extend(to_local(more)),
            }
        };
        // Phase 2: every other set of that weight, each found one excluded.
        let mut sets = vec![first];
        let global = |sets: Vec<Vec<usize>>| -> Vec<Vec<usize>> {
            sets.into_iter().map(to_global).collect()
        };
        loop {
            if sets.len() > cap {
                return Minima::OverCap {
                    weight,
                    sets: global(sets),
                };
            }
            if Instant::now() >= deadline {
                return Minima::Partial {
                    weight,
                    sets: global(sets),
                };
            }
            match solver.solve(&support, &cycles, &sets, weight, deadline) {
                Err(_) => {
                    return Minima::Partial {
                        weight,
                        sets: global(sets),
                    }
                }
                Ok(None) => {
                    return Minima::All {
                        weight,
                        sets: global(sets),
                    }
                }
                Ok(Some((cost, set))) => {
                    let dropped = to_global(set.clone());
                    match cycle_batch(n, arrows, &kept_without(arrows.len(), &dropped), deadline) {
                        Err(_) => {
                            return Minima::Partial {
                                weight,
                                sets: global(sets),
                            }
                        }
                        Ok(more) if more.is_empty() => {
                            debug_assert_eq!(cost, weight);
                            sets.push(set);
                        }
                        Ok(more) => cycles.extend(to_local(more)),
                    }
                }
            }
        }
    }
}

fn kept_without(m: usize, set: &[usize]) -> Vec<bool> {
    let mut kept = vec![true; m];
    for &k in set {
        kept[k] = false;
    }
    kept
}

/// Strongly connected components of `n` nodes over the arrows kept;
/// iterative Tarjan. Returns each node's component.
pub(crate) fn scc(n: usize, arrows: &[Arrow], kept: &[bool]) -> Vec<usize> {
    let mut out = vec![Vec::new(); n];
    for (k, a) in arrows.iter().enumerate() {
        if kept[k] {
            out[a.from].push(a.to);
        }
    }
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut comp = vec![usize::MAX; n];
    let (mut next, mut ncomp) = (0, 0);
    for root in 0..n {
        if index[root] != usize::MAX {
            continue;
        }
        let mut call: Vec<(usize, usize)> = vec![(root, 0)];
        index[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on_stack[root] = true;
        while let Some(&mut (v, ref mut i)) = call.last_mut() {
            if *i < out[v].len() {
                let w = out[v][*i];
                *i += 1;
                if index[w] == usize::MAX {
                    index[w] = next;
                    low[w] = next;
                    next += 1;
                    stack.push(w);
                    on_stack[w] = true;
                    call.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
            } else {
                call.pop();
                if let Some(&(u, _)) = call.last() {
                    low[u] = low[u].min(low[v]);
                }
                if low[v] == index[v] {
                    while let Some(w) = stack.pop() {
                        on_stack[w] = false;
                        comp[w] = ncomp;
                        if w == v {
                            break;
                        }
                    }
                    ncomp += 1;
                }
            }
        }
    }
    comp
}

/// For kept arrows inside a strongly connected component, the shortest cycle
/// through each, duplicates removed; at most [`BATCH`], and `OutOfTime`
/// once the deadline has passed (one deadline covers cycle finding too).
pub fn cycle_batch(
    n: usize,
    arrows: &[Arrow],
    kept: &[bool],
    deadline: Instant,
) -> Result<Vec<Vec<usize>>, OutOfTime> {
    let comp = scc(n, arrows, kept);
    let mut out = vec![Vec::new(); n];
    for (k, a) in arrows.iter().enumerate() {
        if kept[k] && comp[a.from] == comp[a.to] {
            out[a.from].push(k);
        }
    }
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for (k0, a0) in arrows.iter().enumerate() {
        if !kept[k0] || comp[a0.from] != comp[a0.to] {
            continue;
        }
        if found.len() >= BATCH {
            break;
        }
        if Instant::now() >= deadline {
            return Err(OutOfTime { bound: 0 });
        }
        // The shortest path from a0.to back to a0.from.
        let mut parent: Vec<Option<usize>> = vec![None; n];
        let mut visited = vec![false; n];
        visited[a0.to] = true;
        let mut queue = VecDeque::from([a0.to]);
        'bfs: while let Some(x) = queue.pop_front() {
            for &k in &out[x] {
                let y = arrows[k].to;
                if visited[y] {
                    continue;
                }
                visited[y] = true;
                parent[y] = Some(k);
                if y == a0.from {
                    break 'bfs;
                }
                queue.push_back(y);
            }
        }
        let mut cycle = vec![k0];
        let mut at = a0.from;
        while at != a0.to {
            let pk = parent[at].expect("one component: a path back");
            cycle.push(pk);
            at = arrows[pk].from;
        }
        let mut key = cycle.clone();
        key.sort_unstable();
        if seen.insert(key) {
            found.push(cycle);
        }
    }
    Ok(found)
}

/// A branch and bound over the cycles (spec 0515 S3): exact, with no
/// dependency, but slow beyond small components. A lower bound from
/// disjoint uncovered cycles, each its cheapest arrow.
#[derive(Debug, Default)]
pub struct BranchAndBound {
    #[cfg(debug_assertions)]
    contract: Contract,
}

impl HittingSet for BranchAndBound {
    fn solve(
        &mut self,
        support: &[u64],
        cycles: &[Vec<usize>],
        nogoods: &[Vec<usize>],
        bound: u64,
        deadline: Instant,
    ) -> Result<Option<(u64, Vec<usize>)>, OutOfTime> {
        #[cfg(debug_assertions)]
        self.contract.check(cycles, nogoods, bound);
        let mut s = Search {
            cycles,
            support,
            nogoods,
            chosen: vec![false; support.len()],
            banned: vec![false; support.len()],
            best: bound.saturating_add(1),
            best_set: None,
            deadline,
            nodes: 0,
            root_bound: None,
        };
        match s.run(0) {
            Err(()) => Err(OutOfTime {
                bound: s.root_bound.unwrap_or(0),
            }),
            Ok(()) => Ok(s.best_set.map(|set| (s.best, set))),
        }
    }
}

struct Search<'a> {
    cycles: &'a [Vec<usize>],
    support: &'a [u64],
    nogoods: &'a [Vec<usize>],
    chosen: Vec<bool>,
    banned: Vec<bool>,
    best: u64,
    best_set: Option<Vec<usize>>,
    deadline: Instant,
    nodes: u64,
    root_bound: Option<u64>,
}

impl Search<'_> {
    fn run(&mut self, cost: u64) -> Result<(), ()> {
        self.nodes += 1;
        if self.nodes.is_multiple_of(1024) && Instant::now() >= self.deadline {
            return Err(());
        }
        if self
            .nogoods
            .iter()
            .any(|g| g.iter().all(|&e| self.chosen[e]))
        {
            return Ok(());
        }
        let mut used = vec![false; self.support.len()];
        let mut bound = cost;
        let mut pick: Option<(usize, usize)> = None; // (available, cycle)
        for (ci, c) in self.cycles.iter().enumerate() {
            if c.iter().any(|&e| self.chosen[e]) {
                continue;
            }
            let avail: Vec<usize> = c.iter().copied().filter(|&e| !self.banned[e]).collect();
            if avail.is_empty() {
                return Ok(());
            }
            if pick.is_none_or(|(a, _)| avail.len() < a) {
                pick = Some((avail.len(), ci));
            }
            if avail.iter().all(|&e| !used[e]) {
                bound += avail.iter().map(|&e| self.support[e]).min().unwrap_or(0);
                for &e in &avail {
                    used[e] = true;
                }
            }
        }
        self.root_bound.get_or_insert(bound);
        if bound >= self.best {
            return Ok(());
        }
        let Some((_, ci)) = pick else {
            self.best = cost;
            self.best_set = Some(
                (0..self.support.len())
                    .filter(|&e| self.chosen[e])
                    .collect(),
            );
            return Ok(());
        };
        let mut avail: Vec<usize> = self.cycles[ci]
            .iter()
            .copied()
            .filter(|&e| !self.banned[e])
            .collect();
        avail.sort_by_key(|&e| (self.support[e], e));
        let mut banned_here = Vec::new();
        let mut result = Ok(());
        for &e in &avail {
            self.chosen[e] = true;
            result = self.run(cost + self.support[e]);
            self.chosen[e] = false;
            if result.is_err() {
                break;
            }
            self.banned[e] = true;
            banned_here.push(e);
        }
        for e in banned_here {
            self.banned[e] = false;
        }
        result
    }
}

/// The inner trait's contract, checked in debug builds: cycles and nogoods
/// only appended to, the bound never raised.
#[cfg(debug_assertions)]
#[derive(Debug, Default)]
struct Contract {
    cycles: Vec<Vec<usize>>,
    nogoods: Vec<Vec<usize>>,
    bound: Option<u64>,
}

#[cfg(debug_assertions)]
impl Contract {
    fn check(&mut self, cycles: &[Vec<usize>], nogoods: &[Vec<usize>], bound: u64) {
        assert!(
            cycles.starts_with(&self.cycles) && nogoods.starts_with(&self.nogoods),
            "HittingSet: cycles and nogoods may only be appended to"
        );
        assert!(
            self.bound.is_none_or(|b| bound <= b),
            "HittingSet: the bound may not increase"
        );
        self.cycles = cycles.to_vec();
        self.nogoods = nogoods.to_vec();
        self.bound = Some(bound);
    }
}

pub use highs_solver::Highs;

mod highs_solver {
    use super::{HittingSet, OutOfTime};
    use highs::{Col, ColProblem, HighsModelStatus, Model, Sense};
    use std::time::Instant;

    /// HiGHS's integer program (spec 0515 S4): one model per component, a
    /// binary column per arrow, a row per cycle (at least one arrow of it)
    /// and per nogood (not all of it), and the support bound as a row added
    /// when it first falls below the total. Rows are added between solves,
    /// never rebuilt.
    pub struct Highs {
        threads: u32,
        model: Option<Model>,
        cols: Vec<Col>,
        cycles_added: usize,
        nogoods_added: usize,
        bound_added: Option<u64>,
        #[cfg(debug_assertions)]
        contract: super::Contract,
    }

    /// HiGHS's random seed, fixed so that a run is repeatable (S4).
    const SEED: i32 = 0;

    impl Highs {
        /// One thread unless asked otherwise: four runs at a time must not
        /// take every core of a shared host (S4).
        pub fn new(threads: u32) -> Self {
            Highs {
                threads: threads.max(1),
                model: None,
                cols: Vec::new(),
                cycles_added: 0,
                nogoods_added: 0,
                bound_added: None,
                #[cfg(debug_assertions)]
                contract: super::Contract::default(),
            }
        }
    }

    impl HittingSet for Highs {
        fn solve(
            &mut self,
            support: &[u64],
            cycles: &[Vec<usize>],
            nogoods: &[Vec<usize>],
            bound: u64,
            deadline: Instant,
        ) -> Result<Option<(u64, Vec<usize>)>, OutOfTime> {
            #[cfg(debug_assertions)]
            self.contract.check(cycles, nogoods, bound);
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(OutOfTime { bound: 0 });
            }
            let mut model = self.model.take().unwrap_or_else(|| {
                let mut model = Model::new(ColProblem::default());
                model.set_sense(Sense::Minimise);
                model.set_option("threads", self.threads as i32);
                model.set_option("random_seed", SEED);
                model.set_option("mip_rel_gap", 0.0);
                // Supports as floating point: exact below 2^53 (S4).
                self.cols = support
                    .iter()
                    .map(|&s| model.add_integer_column(s as f64, 0.0..=1.0, []))
                    .collect();
                model
            });
            for c in &cycles[self.cycles_added..] {
                model.add_row(1.0.., c.iter().map(|&k| (self.cols[k], 1.0)));
            }
            self.cycles_added = cycles.len();
            for g in &nogoods[self.nogoods_added..] {
                model.add_row(
                    ..=(g.len() as f64 - 1.0),
                    g.iter().map(|&k| (self.cols[k], 1.0)),
                );
            }
            self.nogoods_added = nogoods.len();
            let total: u64 = support.iter().sum();
            if bound < total && self.bound_added.is_none_or(|b| bound < b) {
                model.add_row(
                    ..=(bound as f64),
                    support
                        .iter()
                        .enumerate()
                        .map(|(k, &s)| (self.cols[k], s as f64)),
                );
                self.bound_added = Some(bound);
            }
            model.set_option("time_limit", left.as_secs_f64());
            let solved = model.solve();
            let result = match solved.status() {
                HighsModelStatus::Optimal => {
                    let solution = solved.get_solution();
                    let set: Vec<usize> = solution
                        .columns()
                        .iter()
                        .enumerate()
                        .filter(|&(_, &x)| x > 0.5)
                        .map(|(k, _)| k)
                        .collect();
                    let cost = set.iter().map(|&k| support[k]).sum();
                    debug_assert_eq!(cost, solved.objective_value().round() as u64);
                    Ok(Some((cost, set)))
                }
                HighsModelStatus::Infeasible => Ok(None),
                _ => {
                    // The bound proven when cut off: HiGHS's MIP dual bound,
                    // rounded up (the optimum is an integer).
                    let dual = solved.double_info_value(c"mip_dual_bound").unwrap_or(0.0);
                    let bound = if dual.is_finite() && dual > 0.0 {
                        (dual - 1e-6).ceil() as u64
                    } else {
                        0
                    };
                    Err(OutOfTime { bound })
                }
            };
            self.model = Some(Model::from(solved));
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SplitMix64, as `generate`'s, for repeatable random graphs.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// 3,000 random graphs: 2 to 6 nodes, 2 to 10 arrows, supports 1 to 3.
    fn small_graphs() -> Vec<(usize, Vec<Arrow>)> {
        let mut rng = Rng(12345);
        (0..3000)
            .map(|_| {
                let n = 2 + rng.below(5) as usize;
                let m = 2 + rng.below(9) as usize;
                let arrows = (0..m)
                    .map(|_| {
                        let from = rng.below(n as u64) as usize;
                        let mut to = rng.below(n as u64) as usize;
                        if to == from {
                            to = (from + 1) % n;
                        }
                        Arrow {
                            from,
                            to,
                            support: 1 + rng.below(3),
                            fixed: false,
                        }
                    })
                    .collect();
                (n, arrows)
            })
            .collect()
    }

    fn acyclic(n: usize, arrows: &[Arrow], kept: &[bool]) -> bool {
        let comp = scc(n, arrows, kept);
        let mut seen = HashSet::new();
        comp.iter().all(|c| seen.insert(*c))
    }

    /// Every minimum set, by trying every subset; `None` when acyclic.
    fn brute_force(n: usize, arrows: &[Arrow]) -> Option<(u64, Vec<Vec<usize>>)> {
        let m = arrows.len();
        let mut best: Option<u64> = None;
        let mut sets = Vec::new();
        for mask in 0u32..(1 << m) {
            let kept: Vec<bool> = (0..m).map(|k| mask >> k & 1 == 0).collect();
            if !acyclic(n, arrows, &kept) {
                continue;
            }
            let set: Vec<usize> = (0..m).filter(|&k| !kept[k]).collect();
            let w = set.iter().map(|&k| arrows[k].support).sum();
            match best {
                Some(b) if w > b => {}
                Some(b) if w == b => sets.push(set),
                _ => {
                    best = Some(w);
                    sets = vec![set];
                }
            }
        }
        sets.sort();
        (best != Some(0)).then(|| (best.unwrap(), sets))
    }

    fn check_against_brute_force(exact: &mut dyn ExactMinima) {
        let mut checked = 0;
        for (round, (n, arrows)) in small_graphs().into_iter().enumerate() {
            let Some((weight, sets)) = brute_force(n, &arrows) else {
                continue;
            };
            match exact.minima(n, &arrows, 1000, Duration::from_secs(60)) {
                Minima::All {
                    weight: w,
                    sets: mut found,
                } => {
                    found.sort();
                    assert_eq!((w, &found), (weight, &sets), "round {round}: {arrows:?}");
                }
                other => panic!("round {round}: {other:?}"),
            }
            checked += 1;
        }
        assert_eq!(checked, 2015);
    }

    #[test]
    fn matches_brute_force() {
        check_against_brute_force(&mut LoopMinima::new(BranchAndBound::default));
    }

    /// A solver that sleeps and finds nothing new: the deadline must stop
    /// the loop, cycle finding included, with no call after it.
    struct Sleepy {
        nap: Duration,
        calls_after_deadline: std::rc::Rc<std::cell::Cell<u32>>,
    }

    impl HittingSet for Sleepy {
        fn solve(
            &mut self,
            support: &[u64],
            _cycles: &[Vec<usize>],
            _nogoods: &[Vec<usize>],
            _bound: u64,
            deadline: Instant,
        ) -> Result<Option<(u64, Vec<usize>)>, OutOfTime> {
            if Instant::now() >= deadline {
                self.calls_after_deadline
                    .set(self.calls_after_deadline.get() + 1);
            }
            std::thread::sleep(self.nap);
            // Drop nothing but the first arrow: cycles always remain.
            Ok(Some((support[0], vec![0])))
        }
    }

    #[test]
    fn deadline_covers_cycle_finding() {
        // A complete digraph on 60 nodes: thousands of cycles, many rounds.
        let n = 60;
        let arrows: Vec<Arrow> = (0..n)
            .flat_map(|u| (0..n).filter(move |&v| v != u).map(move |v| (u, v)))
            .map(|(from, to)| Arrow {
                from,
                to,
                support: 1,
                fixed: false,
            })
            .collect();
        let late = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut exact = LoopMinima::new(|| Sleepy {
            nap: Duration::from_millis(50),
            calls_after_deadline: late.clone(),
        });
        let t = Instant::now();
        let found = exact.minima(n, &arrows, 10, Duration::from_millis(300));
        assert!(matches!(found, Minima::OutOfTime { .. }), "{found:?}");
        assert_eq!(late.get(), 0, "a solver call after the deadline");
        // Wide: one nap and one batch past the deadline at most, on a
        // loaded machine.
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
    }

    #[test]
    fn acyclic_component_has_the_empty_minimum() {
        let arrows = [Arrow {
            from: 0,
            to: 1,
            support: 2,
            fixed: false,
        }];
        let found =
            LoopMinima::new(BranchAndBound::default).minima(2, &arrows, 4, Duration::from_secs(1));
        assert_eq!(
            found,
            Minima::All {
                weight: 0,
                sets: vec![Vec::new()]
            }
        );
    }

    #[test]
    #[should_panic(expected = "at least 1")]
    fn a_zero_support_is_refused() {
        let arrows = [
            Arrow {
                from: 0,
                to: 1,
                support: 0,
                fixed: false,
            },
            Arrow {
                from: 1,
                to: 0,
                support: 1,
                fixed: false,
            },
        ];
        LoopMinima::new(BranchAndBound::default).minima(2, &arrows, 4, Duration::from_secs(1));
    }

    #[test]
    fn a_fixed_arrow_is_never_dropped() {
        // A 2-cycle whose cheap side is fixed: the dear side goes.
        let arrows = [
            Arrow {
                from: 0,
                to: 1,
                support: 0,
                fixed: true,
            },
            Arrow::new(1, 0, 5),
        ];
        for found in [
            LoopMinima::new(BranchAndBound::default).minima(2, &arrows, 4, Duration::from_secs(5)),
            LoopMinima::new(|| Highs::new(1)).minima(2, &arrows, 4, Duration::from_secs(5)),
        ] {
            assert_eq!(
                found,
                Minima::All {
                    weight: 5,
                    sets: vec![vec![1]]
                }
            );
        }
    }

    #[test]
    fn highs_matches_brute_force() {
        check_against_brute_force(&mut LoopMinima::new(|| Highs::new(1)));
    }

    #[test]
    fn highs_matches_branch_and_bound() {
        // Components of 6 to 12 nodes, small enough for both.
        let mut rng = Rng(777);
        let mut compared = 0;
        for round in 0..200 {
            let n = 6 + rng.below(7) as usize;
            let m = n + rng.below(2 * n as u64) as usize;
            let arrows: Vec<Arrow> = (0..m)
                .map(|_| {
                    let from = rng.below(n as u64) as usize;
                    let to = (from + 1 + rng.below(n as u64 - 1) as usize) % n;
                    Arrow {
                        from,
                        to,
                        support: 1 + rng.below(3),
                        fixed: false,
                    }
                })
                .collect();
            let limit = Duration::from_secs(60);
            let a = LoopMinima::new(BranchAndBound::default).minima(n, &arrows, 64, limit);
            let b = LoopMinima::new(|| Highs::new(1)).minima(n, &arrows, 64, limit);
            let normal = |x: Minima| match x {
                Minima::All { weight, mut sets } => {
                    sets.sort();
                    ("all", weight, sets)
                }
                Minima::OverCap { weight, sets } => ("over", weight, vec![vec![]; sets.len()]),
                other => panic!("round {round}: {other:?}"),
            };
            assert_eq!(normal(a), normal(b), "round {round}: {arrows:?}");
            compared += 1;
        }
        assert_eq!(compared, 200);
    }
}
