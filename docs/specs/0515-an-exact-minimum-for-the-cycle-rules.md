<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0515 — an exact minimum for the cycle rules, behind a feature

Status: implemented
Implemented in: 2026-12-01
Amended by: docs/specs/0516-the-exact-phase-and-highs-linked-always.md
        (S12 to S16: HiGHS linked always, on corpus-lab; G3, N3, S5, S8 as
        amended there; S3: `Arrow.fixed`, arrows never dropped)
App: seriation
Refs: docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (step 2: the layers of strict evidence and the fill this serves;
        G7: abstaining is always allowed),
      sstic2027 `notes/note-from-oss-2026-12-01-three-additions-results.md`
        (the measurements that favor UI: the reason for an exact solver),
      sstic2027 `notes/note-from-fable-2026-12-01-for-oss-an-exact-solver-in-rust.md`
        (the user's request: a Rust wrapper around HiGHS, kept handy),
      sstic2027 `notes/note-from-oss-2026-12-01-exact-solver-checks-and-estimate.md`
        (the crates, nixpkgs and licenses, as checked)

## Background

When strict evidence leaves a cycle among snapshots, a rule must drop
arrows to break it. The candidate rules weigh each arrow by its support
(how many files direct it):
- **M:** the unique minimum set;
- **U:** the union of all minimum sets;
- **UI:** U where the minimum sets are known in time, the greedy
  put-back rule (I) elsewhere;
- **MI:** M where the minimum is unique, I elsewhere.

Each of them needs every minimum set of arrows whose removal leaves the
component acyclic: a minimum weighted feedback arc set, which is
NP-hard.

The benchmark of 2026-12-01 (`stash/cyclebench`, outside the tree)
computed it as a hitting set over cycles:
1. solve an integer program over the cycles known so far;
2. add the cycles that the solution leaves, in batches: the shortest
   cycle through each kept arrow;
3. solve again, until no cycle is left.

Each further minimum set comes from excluding the sets already found.
HiGHS solved the program, through a Python worker. Components of 40 to
60 snapshots and 500 to 800 arrows solve in under 1 s. At 200 snapshots,
half the components exceed a 120 s limit, and the rules fall back or
abstain there.

The results (restricted scoring, 14 days) favor UI over I. It removes
2 to 44 % of I's errors, depending on the model. So the user wants the
exact minimum in Rust, around HiGHS, kept handy: in the library, so the
benchmark becomes one program and later specs can adopt a rule without
new plumbing.

## Goals

- **G1.** Every minimum set of a component, up to a cap, within a time
  limit, with a status that says which of the three outcomes happened.
- **G2.** The solver behind a small trait that names no solver, so
  another (SAT, SCIP, CP-SAT) can replace HiGHS without touching
  callers.
- **G3.** HiGHS as the first solver, behind a cargo feature off by
  default: the released tools gain no C or C++ dependency until a spec
  adopts a rule that needs it.
- **G4.** The same answers as the benchmark's Python route, and no
  slower.

## Non-goals

- **N1. No cycle rule in the tools.** M, U, UI and MI stay in the
  benchmark. Adopting one in git seriate is the layers spec's decision
  (0506 step 2), which needs this one first.
- **N2. No approximation, and no best set on a time-out.** Each solve
  covers only the cycles known so far, so its solution, and HiGHS's
  incumbent, may still leave a cycle: neither is a feedback arc set. A
  time-out therefore returns only a lower bound (S2). Using I's set as
  an upper bound, to prove I's set minimum when the two meet, is left
  to the benchmark.
- **N3. No bundled HiGHS build in Nix.** The derivations link nixpkgs'
  HiGHS; compiling the bundled C++ source with CMake is left to builds
  outside Nix.
- **N4. No other solver now.** The outer trait (S2) leaves room for them (G2);
  none is checked or built.

## Specification

- **S1. A module `seriation::minimum`,** always compiled, with no
  dependency. No tool calls it yet, and it is not a stable interface
  until a spec adopts a rule over it. It contains:
  - `Arrow { from, to, support }` over a component's snapshots,
    numbered from 0;
  - `cycle_batch(n, arrows, kept, deadline)`: for each kept arrow inside
    a strongly connected component, the shortest cycle through it.
    Duplicates removed, at most `BATCH` (500) per call, and an
    out-of-time error once the deadline passes;
  - `LoopMinima<S: HittingSet>`: the loop above, an implementation of
    S2's outer trait over a solver of the inner one.
  - **Precondition:** every support is at least 1. With a support of 0,
    a superset of a minimum set is also minimum, and excluding the sets
    already found (the nogoods) would miss some.
- **S2. Two traits.**
  - **The outer one, which callers and rules depend on:** component in,
    `Minima` out. A solver with lazy constraints (SCIP) or its own
    enumeration (a SAT route blocking each set found) implements it
    directly, with no outer loop:

    ```rust
    pub trait ExactMinima {
        fn minima(&mut self, n: usize, arrows: &[Arrow], cap: usize,
                  limit: Duration) -> Minima;
    }
    ```

  - **The inner one, for loop-based solvers** such as HiGHS:

  ```rust
  pub trait HittingSet {
      /// The cheapest set of arrows of total support at most `bound` that
      /// meets every cycle and contains no nogood whole; `Ok(None)` when
      /// there is none; `Err(OutOfTime { bound })` when `deadline` passes
      /// first, with the best lower bound proven, if any.
      fn solve(&mut self, support: &[u64], cycles: &[Vec<usize>],
               nogoods: &[Vec<usize>], bound: u64, deadline: Instant)
          -> Result<Option<(u64, Vec<usize>)>, OutOfTime>;
  }
  ```

  - **The inner trait's contract across calls:** one solver value serves
    one component. Between calls, `cycles` and `nogoods` only grow, by
    appending, which lets an implementation add rows instead of
    rebuilding. A debug build panics if that is broken.

  `Minima` is one of:
  - `All { weight, sets }`: every minimum set;
  - `OverCap { weight, sets }`: more than `cap`, and the first `cap + 1`
    found;
  - `Partial { weight, sets }`: the minimum weight is proven, and the
    sets listed are minimum, but the deadline passed before all were
    found. UI treats it as a time-out; the benchmark counts it apart;
  - `OutOfTime { bound }`: the minimum weight is not proven. `bound` is
    the larger of two lower bounds: the optimum of the last finished
    round, and the dual bound of the round cut off.

  One deadline covers the component's whole search, cycle finding
  included. The benchmark's first grid ran past its limit by hours
  because only the solver's time was counted.
- **S3. `BranchAndBound`,** always compiled: the benchmark's
  branch-and-bound over the cycles, with a lower bound from disjoint
  cycles, as a second implementation of the inner trait. It is exact but
  slow beyond small components, and lets the trait's tests run without
  the feature.
- **S4. `Highs`, behind the feature `exact-highs`:**
  - the `highs` crate (MIT) over `highs-sys` (MIT or Apache-2.0);
  - one model per component. A cycle is a row: the sum of its arrows'
    variables is at least 1. A nogood is a row: at most its size minus
    1. The support bound is a row, added when a call's bound first falls
    below the total support (phase 1 needs none; phase 2 one, at the
    minimum weight), and again only if it falls further: the `highs`
    crate can add rows but not change their bounds, and the contract
    lets the bound only decrease. Rows are added between solves
    (`SolvedModel` → `Model`, `add_row`), never by rebuilding;
  - `time_limit` set to the time left before the deadline, and
    `mip_rel_gap` set to 0. HiGHS checks its limit at intervals, so the
    last solve may overrun the deadline a little;
  - `threads` set to 1 by default (a parameter), and `random_seed`
    fixed. Otherwise `OverCap`'s "first `cap + 1`" and the timings
    vary from run to run, and parallel runs take every core of a
    shared host;
  - supports go to HiGHS as floating point, exact below 2^53. The
    objective read back is rounded to an integer, and an arrow is in
    the set when its variable is above 0.5;
  - an optimal status gives the set; infeasible gives `Ok(None)`; any
    other status gives `OutOfTime`, with HiGHS's MIP dual bound read
    from its info values;
  - quiet: no output from HiGHS.
- **S5. Linking HiGHS:**
  - the feature enables `highs-sys`'s `discover`: pkg-config finds a
    system HiGHS, and the bundled CMake build runs only when none is
    found;
  - in Nix, the derivations that enable the feature add nixpkgs'
    `highs`, `pkg-config` and `rustPlatform.bindgenHook`, since
    `highs-sys` runs bindgen against the installed headers;
  - the feature's derivations have no CMake among their build inputs.
    If pkg-config ever fails to find HiGHS, the bundled fallback then
    cannot run and the build fails loudly;
  - no released derivation enables the feature.
- **S6. HiGHS's version:**
  - the pin's 1.14.0 is used first. `highs-sys` accepts a system HiGHS
    from 1.5.0, and generates its bindings from that version's headers,
    so a function the `highs` wrapper needs and 1.14 lacks fails at
    compile time, not silently;
  - compiling covers missing functions, not behavior that differs
    between 1.14 and 1.16; tests 3 to 5 decide that;
  - if either fails, `highs` alone comes from nixpkgs unstable (1.16.0),
    a second source used only by the feature's derivations. 1.16.0 is
    the version the crate targets, so 1.14 gets no long effort;
  - the outcome is recorded below.
- **S7. A check with the feature on,** in `scripts/check --nix`:
  seriation's tests with `--features exact-highs`.
- **S8. The workspace-hack** (hakari) must not pull HiGHS into the
  released builds. Hakari resolves every feature, so it would add
  bindgen's build dependencies (regex, itertools 0.11, libc's features)
  to workspace-hack. `.config/hakari.toml` therefore excludes `highs`
  and `highs-sys` from its traversal.

## Alternatives considered

- **Keep the Python worker** (`solver.py`, scipy's HiGHS). It works and
  is measured, but the benchmark then needs a Python environment beside
  the Rust program, and the tools could not use it. The user asked for
  Rust.
- **Write the solver.** The branch-and-bound (S3) is that solver. On
  model (c), components of 40 to 60 snapshots exhausted 2 million nodes
  where HiGHS took under a second, so it cannot be the main route.
- **`good_lp`** (a modeling layer over several solvers). It rebuilds
  the problem for each solve; the method adds rows to a solved model,
  which `highs` allows directly.
- **The bundled HiGHS build in Nix:** a C++ build of HiGHS in every
  derivation that enables the feature, when nixpkgs already packages
  it.

## Test plan

Without the feature:
1. `minimum::tests::matches_brute_force`: on 3,000 random graphs (2 to
   6 nodes, 2 to 10 arrows, supports 1 to 3), `minima` with
   `BranchAndBound` gives the same weight and the same minimum sets as
   enumerating every subset. 2,015 of them have a cycle.
2. `minimum::tests::deadline_covers_cycle_finding`: a stub solver that
   sleeps, and a component whose cycle finding takes longer than the
   limit. The loop returns `OutOfTime` and makes no call after the
   deadline. Timing margins are wide, so a loaded machine doesn't fail
   it.

With the feature:

3. `minimum::tests::highs_matches_brute_force`: test 1 with `Highs`.
   `Partial` and `OutOfTime` cannot occur at these sizes, and the test
   fails if they do.
4. `minimum::tests::highs_matches_branch_and_bound`: on generated
   components small enough for both, the same weight, status and sets.

Acceptance, outside the tree, in the benchmark switched to the module:

5. The grid's three points ((a) and (b) at 200 snapshots, (c) at 60)
   give the same weight, status and sets as `solver.py`, component by
   component.
6. Time no worse than the Python route on the same components, totals
   over the components, both with one thread, within a tolerance of
   20 % on a shared host.
7. `scripts/check --nix` passes, and the released derivations'
   dependency closures are unchanged. The feature's test binary links
   nixpkgs' `libhighs`.

## Measured outcome

2026-12-01, on the development VM (shared host), HiGHS 1.14.0 from the
repository's nixpkgs pin.

- **S6, HiGHS's version:** the pin's 1.14.0 works. `highs-sys` 1.16.0
  generated its bindings against 1.14's headers, the `highs` wrapper
  compiled, and tests 3 to 5 agree. No second nixpkgs source.
- **Tests 1 to 4:** pass, with and without the feature, in the working
  tree and in the Nix check `seriation-exact-highs` (`ci`'s member).
  That check runs with no CMake on PATH, and its test binary links
  `${highs}/lib/libhighs.so.1`.
- **Acceptance 5:** the benchmark's three points: (a) and (b) at 200
  snapshots, ten seeds each, and (c) at 60, 90 runs. Each component was
  solved by `solver.py` and by `LoopMinima<Highs>` with the same cap
  (64) and limit (120 s). All 127 components agree: 125 `All`, with the
  same weight and the same minimum sets, and 2 `OverCap` on both sides,
  with the same weight.
- **Acceptance 6:** 79.5 s in total for the Rust route against 120.4 s
  for `solver.py`, over the same 127 components, two runs at a time.
  The thread counts were not matched: the Rust route ran on one thread;
  scipy's `milp` exposes no thread option and ran HiGHS's default. So
  the Rust route is faster with at most as many threads, which meets
  the acceptance.
- **Acceptance 7:** `scripts/check` and `scripts/check --nix` pass. The
  `prototools` bundle's runtime closure lists the same 14 store paths,
  by name, as at the commit before this one.
- **Not measured:** components where the time limit binds. On them only
  the status is comparable, since each route's bound and partial sets
  depend on where it was cut off.
