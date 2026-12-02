<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0516 — the exact phase (`--phase highs`), and HiGHS linked always

Status: implemented
Implemented in: 2026-12-02
App: seriation, git-seriate
Refs: docs/specs/0515-an-exact-minimum-for-the-cycle-rules.md (the
        solver this phase calls; its G3, N3, S5 and S8 amended here),
      docs/specs/0510-the-sort-s-phases-by-name-and-a-given-start.md (S1:
        phases by name; S3: the start; S6: `--order-out`),
      docs/specs/0511-phase-2-keeps-its-promise.md (hint order binds the
        steps after Hints),
      docs/specs/0512-an-element-wise-comparator-for-descriptors.md and
        0513 (the comparator), 0514 (the build info: the producer),
      docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (step 2: layers of strict evidence, then a fill; G7),
      sstic2027 `notes/note-from-fable-2026-12-01-for-oss-phase-highs-in-the-tools.md`
        (the user's decisions),
      sstic2027 `notes/note-from-oss-2026-12-01-three-additions-results.md`
        (UI measured on generated corpora)

## Background

On generated corpora, UI breaks containment cycles better than any
other rule measured. UI is the union of the minimum sets where the
exact search finishes, the greedy put-back rule (I) where it doesn't.
At the open bench's date precision (restricted scoring, 14 days), it
scored 0.948 to 0.971 against 0.890 to 0.944 for abstaining, over the
four points measured. On seriate-tuto's C++ bench, containment first, then
dates, scored 0.974 against today's sort at 0.943 (0008 S64).

0515 put the exact minimum in `seriation` behind a feature that is off
by default, so the released tools could not use it. The user's intent
was the opposite: the code in the released `git-seriate`, ready and
triggered only on request. Trying a rule on a corpus only seriate-tuto
can run should be a flag, not a release. Only we use this version, so
there's no reason for a feature split.

Phase 3 (containment) can't serve as the phase's input as it stands.
Its graph keeps one edge per judgment: per file, per pair of instances
within the window. Two instances of one version give an edge each way,
and a pair whose files disagree keeps edges both ways. Its greedy search
minimizes backward edges over the whole order and never breaks a cycle.
The exact phase needs arrows per pair of snapshots, with their support.

## Goals

- **G1.** A phase `highs`, never in the default pipeline. It builds
  containment arrows per pair of snapshots, breaks each component's
  cycles by UI, and orders the snapshots so that every kept arrow is
  respected, ties by the incoming order.
- **G2.** HiGHS linked into the tools unconditionally. The Nix builds
  link nixpkgs' HiGHS, with no bundled C++ build.
- **G3.** What the phase did is visible: per component, its outcome and
  the rule applied, and the count of components by outcome.
- **G4.** Optionally, no arrow between snapshots of different
  producers (P), the producer's definition a parameter.
- **G5.** `add` carries a snapshot's build info, so that sort
  repositories built by `add` from one extraction can run P.

## Non-goals

- **N1. Not a default.** The default pipeline is unchanged. Adopting
  the phase is the layers spec's decision (0506 step 2). The name
  `highs` is provisional: a consistent set of names for all the phases
  is proposed for the merge to main (`strict` for this one).
- **N2. No new extraction.** Format 4 holds what the phase needs
  (0514's build info, for P).
- **N3. No cache of comparisons.** Without the window, seriate-tuto
  measured 11 to 13 times the run time. A cache waits for a run that
  needs it.
- **N4. No other kind of evidence.** Containment arrows only. Pins and
  dominance stay out until a spec weighs the kinds (0506 G6).
- **N5. No rename across organizations.** A module that moved from one
  organization's path to another's counts as two producers under every
  definition: nothing in the build info links the two paths. R20 met
  one such project, at a cost of 116 true arrows.

## Specification

### The phase, in `seriation`

- **S1. `Step::Exact`,** listed in `Settings::phases` like the others,
  and never in the legacy order. Its settings:
  - `exact_limit`: the time per component, 120 s;
  - `exact_cap`: the minimum sets enumerated, 64;
  - `separate_producers`: P, off. The producer's definition is the
    caller's (S6, S9).
- **S2. The arrows.**
  - For each file, each pair of its instances within `window` (as
    phase 3), of **different** versions: the comparator's verdict.
    Equal versions give no verdict.
  - Per pair of snapshots: `forward` and `backward`, the files ordering
    the pair each way. An arrow when exactly one is non-zero, with that
    count as its support. A pair whose files disagree gets no arrow,
    and is counted (S7): the direct measure of how often containment
    contradicts itself.
  - This is seriate-tuto's strict evidence (0008, S62's row 2, the
    evidence of S61 and S64): at least one file directed one way, none
    the other, by the `elements` comparator. The one difference is the
    window: tuto's figures used none. Comparisons with them run with
    `--window none` (test 12).
  - **Undated input:** the window is by build time, as phase 3's. When
    build times don't date the snapshots, run with `--window none`, as
    for phase 3.
  - With `separate_producers`: no verdict between two snapshots whose
    producer sets (S6) are both non-empty and disjoint.
  - The comparator is told when each file is done, and unreadable
    versions are counted, as in phase 3.
- **S3. Hint blocks are fixed units** when Hints ran earlier in the
  list (0511).
  - Each hint group, as Hints left it, is one unit; every other
    snapshot is a unit of its own. The phase works on units.
  - **Arrows between units:** S2's verdicts summed over the units'
    members, with the same rule (an arrow when exactly one direction
    is non-zero).
  - **Hint order between blocks:** Hints leaves the groups in
    non-decreasing hint order (0511's placement), and each pair of
    consecutive blocks in that order gives a **fixed** arrow. Fixed
    arrows are never droppable:
    - a cycle's row in the hitting set lists only its droppable arrows;
    - G and the put-back skip fixed arrows.

    0515's `Arrow` gains `fixed: bool` for this. A cycle has at least
    one droppable arrow, since hint order is acyclic. Fixed arrows carry
    no support, and none is reported as one.
  - **Inside a block:** the order is the one Hints left, never
    changed. Containment verdicts between two members that run against
    it are counted in the report, not used.

  0511's promise is kept exactly: arrows alone would not keep a block
  contiguous.
- **S4. Breaking cycles: UI, per strongly connected component.**
  - `ExactMinima` (0515) with `exact_limit` and `exact_cap`:
    - `All`: the union of the minimum sets is dropped (U);
    - `Partial`, `OverCap` or `OutOfTime`: I's drops.
  - **I:** drop the weakest arrow inside a component until no cycle is
    left (G), then put back each dropped arrow, heaviest first, if it
    makes no cycle.
  - **Ties, in G and in the put-back:** by the incoming position of
    the arrow's tail, then of its head. Never by identity or by the
    internal snapshot number, which follows identities (the leak found
    twice at seriate-tuto).
- **S5. The order.** A topological order of the units over the kept
  arrows: at each step, among the units with no kept arrow left to
  wait for, the one whose first member is earliest in the incoming
  order. A block then lays out its members in its own order. Units
  with no arrow keep their relative incoming order.
  - Each snapshot is recorded as placed **by an arrow** (some kept
    arrow, in or out, touches its unit) or **by the tie rule** (none
    does).
- **S6. The producer.** `Snapshot` gains
  `producers: Vec<String>`, the producers of its inputs, possibly
  empty. `seriation` only compares them: two snapshots have different
  producers only when both sets are non-empty and disjoint. A snapshot
  with no producer keeps all its arrows.
- **S7. The report.**
  - The phase's `PhaseReport` carries what phase 3's does
    (comparisons, signals, unreadable versions, moves), and:
    - the arrows built, and those dropped;
    - the components with a cycle, counted by outcome (`All`,
      `OverCap`, `Partial`, `OutOfTime`);
    - the snapshots placed by an arrow and by the tie rule (S5);
    - the pairs of units the kept arrows' transitive closure orders,
      out of all pairs of units: the evidence's share of the order, and
      so how much the incoming order still decides. Computed with bit
      sets, cheap at these sizes;
    - the pairs of snapshots, and of units, whose files point both ways
      (S2, S3);
    - the containment verdicts inside blocks that ran against the
      blocks' order (S3);
    - with `separate_producers`: the arrows it removed (snapshot
      pairs whose verdicts would have made an arrow), and the
      snapshots with no producer, which keep their arrows;
    - the time spent in the exact search, in total. The limit is per
      component, so a run with many large components can take hours,
      and this says why;
  - one line per component in `Move`'s place, in a new
    `components: Vec<ComponentReport>`: its number of snapshots, the
    arrows inside it, the outcome, the rule applied (U or I), the
    arrows dropped, and the time. **No identity, path or producer:** a
    run on a corpus we can't read must be reportable as printed.

### In `git-seriate`

- **S8. `--phase highs`** in `settle`'s list, with:
  - `--highs-limit SECONDS`, 120;
  - `--highs-cap N`, 64;
  - `--separate-producers DEFINITION`, off unless given, its value
    required. seriate-tuto's R20 (0008 S65) measured the three on the
    open Go bench, 1,386 executables of five projects:
    - `main-major`, **the value to use**: the main module path from
      each Go input's `builds` record, with a trailing major-version
      element (`/v2`, `/v3`, …) removed. Six producers there; +0.0008
      ± 0.0014 after the dates fill, better in 7 seeds of 10 and worse
      in none, a gain within the noise;
    - `main`, kept for experiments: the main module path as recorded.
      It splits a project at each major version: −0.0064, worse in 10
      of 10;
    - `path`, kept for experiments: the `path` line. It splits a
      project at each command too: −0.0055, worse in 10 of 10.
- **S9. Each snapshot's producers:** the set of the chosen field over
  its Go inputs that record build info. It is empty for non-Go inputs,
  stripped builds and snapshots met before format 4. An empty set
  never separates (S2).
- **S10. Records:**
  - `sort phases:` names the phase as `highs`, with its limit, its cap
    and P's field, so a run can be repeated;
  - `settle --stats` prints S7's counts and the per-component lines,
    with no identity. Identities appear only in `--order-out`;
  - `--order-out`: before each snapshot the phase placed, a comment
    line `# highs: by arrow` or `# highs: by tie`. `--start` and
    `score --from` ignore comment lines, so the file still reads as an
    order.

### `add` carries build info

- **S11. `add --builds FILE`:** a YAML file holding a `builds` map, as
  a format-4 snapshot's block records it (0514). It is recorded in the
  new snapshot as extraction would have recorded it, and validated the
  same way. Without the option, `add` records none, as today. A sort
  repository built by `add` from one extraction can then run P without
  extracting again for each seed.

### Linking, amending 0515

- **S12. The feature `exact-highs` is removed.** `highs` and
  `highs-sys` (with `discover`) are regular dependencies of
  `seriation`. 0515's G3 and N3 hold no more: HiGHS is in every build.
- **S13. Every Rust derivation** gains nixpkgs' `highs` in
  `buildInputs`, and `pkg-config` and `rustPlatform.bindgenHook` in
  `nativeBuildInputs`, through `commonArgs`; the dev shell likewise.
  There is still no CMake in any input, so a HiGHS not found fails the
  build (0515 S5). The check `seriation-exact-highs` folds into the
  ordinary tests. The `libhighs` link check moves to a released
  binary, `git-seriate`.
- **S14. hakari:** the traversal exclusion of `highs` and `highs-sys`
  is removed. Every build uses them now, so sharing their features is
  right.
- **S15. On corpus-lab only.** Every derivation and the dev shell
  there. The staged nixpkgs recipe
  (`nixpkgs/pkgs/by-name/gi/git-seriate/package.nix`) and anything
  published to crates.io are not touched. On corpus-lab,
  `nix-build -A nixpkgs-staging` (run only by `check --release
  --staging`) then fails for git-seriate, which now needs HiGHS, and
  that is accepted. What the main line links, and so what the recipe's
  PR and crates.io users get, is decided at the merge.
- **S16. The closure:** the tools gain `highs-1.14.0`, a 5.4 MB
  library that links libstdc++. The outcome below states the closure
  measured, replacing 0515's "unchanged".

## Alternatives considered

- **Keep the feature and add the phase behind it.** Trying the phase on
  seriate-tuto's corpora would then need a build with the feature: a
  release in all but name. The user chose a flag.
- **Feed phase 3's graph to the solver.** Per-file edges, with both
  directions for equal versions and for disagreeing files, would make
  cycles by construction. The benchmark's measurements are on per-pair
  arrows.
- **Hint order as undroppable arrows only,** or refusing the phase
  after Hints. Arrows keep the hint order but not a block's
  contiguity; refusing would make the phase useless with hints. Fixed
  units (S3) keep 0511's promise exactly.
- **Ties by identity.** Cheaper, but it lets names order snapshots,
  which seriate-tuto twice found leaking into scores.

## Test plan

1. `exact::tests::arrows_per_pair`: a hand-built corpus with an equal
   version, a disagreeing pair and an agreeing pair of support 2. The
   arrows are exactly the agreeing pair's, with support 2, and the
   disagreeing pair is counted.
2. `exact::tests::ui_matches_the_benchmark`: on generated corpora, the
   arrows dropped per component equal the benchmark's UI, run on the
   same arrows. The benchmark's G breaks ties by name; for this test it
   takes S4's position rule.
3. `exact::tests::ties_never_by_identity`: two runs with the identities
   permuted, so the internal numbers change and the incoming order
   doesn't. The orders are equal.
4. `exact::tests::hint_order_binds`: Hints then Exact, on a corpus
   whose containment contradicts a hint. The result is in hint order.
5. `exact::tests::producers_separate`: with P, no arrow between
   snapshots of disjoint non-empty producer sets; arrows kept when the
   sets overlap, or one is empty.
6. `exact::tests::blocks_are_units`: Hints then Exact, a block whose
   members' containment runs against their order. The block stays
   contiguous, in its order, and the report counts the verdicts.
7. the producer definitions: `main-major` maps `example.com/x/v2` and
   `example.com/x` to one producer; `path` gives two producers for two
   commands of one module.
8. `exact::tests::topological_ties_by_incoming_order`: snapshots with
   no arrow keep their incoming order.
9. git-seriate end to end: `settle --phase highs` on a small history;
   the `sort phases:` line records the phase's settings, `--stats`
   prints the counts, and `--order-out`'s comment lines read back
   through `--start`.
10. `add --builds FILE`: the snapshot records the map, and `settle
   --stats` counts it as recorded.
11. `scripts/check --nix` and `--release` pass. `git-seriate` links
   nixpkgs' `libhighs`, and the closure gained what S16 states.


12. **Acceptance on real data, outside the tree:** seriate-tuto's ten
   kept C++ repositories (`cpp-flat-all-jittered-s0` to `s9`: flat
   layout, release dates ±30 days). `settle --phase highs` alone,
   `--window none`, from the dated start, scored by seriate-tuto.
   Expected within 0.005 of tuto's construction (containment, then
   dates: 0.9744 / 0.9740), against today's sort at 0.9433 / 0.9404. A
   larger gap is a finding to explain before the phase is used
   elsewhere.## Measured outcome

2026-12-02, on the development VM (shared host), HiGHS 1.14.0 from the
repository's nixpkgs pin.

- **Tests:**
  - 1 and 3 to 10 pass. The library's tests are `exact_*` in
    `seriation/src/tests.rs`, plus `a_fixed_arrow_is_never_dropped` in
    `minimum.rs`; git-seriate's are `tests/highs.rs`;
  - `scripts/check`, `scripts/check --nix` and `scripts/check
    --release` (`ci`, `pypi`, `crates-io`) pass (test 11).
- **Test 2 is not done as written.** Comparing with the benchmark's UI
  on generated corpora needs the benchmark in the tree. In its place:
  - `exact_breaks_a_cycle_by_its_unique_minimum`: U on a known cycle;
  - `exact_put_back_rule`: G and the put-back, ties by rank;
  - `exact_ties_never_by_identity`: I on a three-way tie.

  The benchmark's comparison stays to be run outside the tree.
- **Test 12 passes** (seriate-tuto, 0008 S66, 2026-12-02), on the ten
  C++ repositories `cpp-flat-all-jittered-s0` to `s9`:
  - **the run:** `settle --phase highs --window none` alone, from the
    dated start, with the tools at 2d1d07c4 (git-seriate-fdp
    1c2a9aac…);
  - **the score:** exactly tuto's construction, 0.9744 / 0.9740, paired
    +0.0000 ± 0.0000 over the ten seeds, against today's sort at
    0.9433;
  - **the phase's counts, the same on every seed:**
    - 656,134 arrows;
    - one component with a cycle, 104 snapshots, 48 arrows dropped by
      U in about 4 s;
    - all 1,476 snapshots placed by an arrow: each is touched by a
      kept arrow. That doesn't mean the arrows decide every pair: their
      closure orders 832,605 of 1,088,550 unit pairs (76.5 %), and the
      incoming order, the dates, decides the rest;
    - about 100 s per seed.

  Not checked: whether the orders, not only the scores, are tuto's;
  and the cycle's members.
- **S16, the closure:** the `prototools` bundle's runtime closure
  gains one store path, `highs-1.14.0`: 8.1 MB, its library 5.4 MB.
  libstdc++ (`gcc-lib`) was already in it. 15 store paths against 14.
- **A finding, S13:** nixpkgs' `bindgenHook` appends
  `NIX_CFLAGS_COMPILE` to `BINDGEN_EXTRA_CLANG_ARGS`, and bindgen
  rebuilds whenever that changes. `workspaceBuild` adds `jq`, whose
  headers change it, so the reuse guard (spec 0491) stopped the build.
  The derivations now use `bindgenStableHook` (`nix/rust.nix`), which
  sets the variable from clang's own flags alone, the same in every
  derivation. The dev shell keeps nixpkgs' hook: no guard runs there.
- **The link check:** the `git-seriate` and `git-seriate-fdp`
  derivations check, on Linux, that the binary links nixpkgs'
  `libhighs`, with glibc's `ldd`, which a bare `runCommand` lacks on
  its PATH.
- **Not run:** `check --release --staging`, which S15 expects to fail
  for git-seriate on corpus-lab.
