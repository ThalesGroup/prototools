<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0510 — the sort's phases by name, and a given starting order

Status: implemented
Implemented in: 2026-12-01
App: seriation, git-seriate, git-seriate-fdp
Refs: docs/specs/0451-seriation-the-sort-as-a-library.md (the sort, its
        phases, `Settings`, `PhaseReport`; G2, its order the acceptance
        order),
      docs/specs/0507-scoring-a-given-order.md (`score`: an order taken
        as given after loading, `--from`'s file; S3, the graph built
        before phase 1),
      docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (S2 step 2: a late anti-straddling stage, whose premise this
        lets be measured),
      docs/seriation/design.md, docs/seriation/greedy-search.md (the
        phases; ties broken by position);
      seriate-tuto `docs/specs/0008-lineage-policies.md` (S30, S32: what
        each phase buys, and the rows it could not compute)

## Background

`seriation::sort` runs its phases in one fixed order: load, 1 build
time, 2 order hints (off by default), 3 containment, 4 interleaving
(`seriation/src/lib.rs`, `sort`). The library can skip phases
(`Settings::skip`), but no command line sets that, and no setting
changes the order. Every run starts from the load order, the
identities' byte order.

Measuring what each phase is worth needs other sequences:
- dates, then interleaving alone;
- dates, interleaving, then containment;
- an order computed outside the tool (strict evidence, reciprocal
  averaging, a random draw), then the tool's phases.

seriate-tuto could compute none of them (0008 S30, S32).

The starting order also matters on its own. Every tie the sort breaks
is broken by position (`greedy-search.md`, "Ties"). On a store whose
identities hold release tags, the load order alone agrees with the
truth more than the dates do (seriate-tuto: 0.927 against 0.889). A
run from a random order is the way to measure the sort without that
leak.

## Goals

- **G1.** The command line lists the sort's phases by name, in the
  order they run, each as often as wanted: `settle --phase NAME`,
  repeated.
- **G2.** The sort can start from an order given by the caller instead
  of the load order: `settle --start FILE`.
- **G3.** With neither option, everything is as today: the same order,
  history and reports (0451 G2).
- **G4.** Each phase run reports both scores of the order it leaves,
  whatever its place in the list, and so does the starting order.

## Non-goals

- **N1.** Changing the default order or any phase's algorithm. The
  legacy order stays the default; whether another becomes it is a
  later decision, on measurements (0506 G6).
- **N2.** Averaging, strict evidence or any new ordering in the tool.
  Their orders come in through `--start`.
- **N3.** `score` options. It takes an order and searches nothing;
  `--from` already gives it the order (0507).
- **N4.** Reporting undecided adjacent pairs. A separate question,
  waiting for seriate-tuto's next results.

## Specification

### S1 — The library: a list of phases

`seriation::Settings` gains:

```rust
/// The phases to run, in order; a phase may appear more than once.
/// `None`: the legacy order, from `skip` and `order_hints` (S2).
pub phases: Option<Vec<Step>>,
/// The order to start from: indices into the snapshots passed, each
/// once. `None`: the load order.
pub start: Option<Vec<usize>>,
/// Build phase 3's graph even when no phase uses it, so that every
/// report carries the edge score (S5).
pub score_edges: bool,

pub enum Step { BuildTime, Hints, Containment, Interleaving }
```

Loading is not a step: it always happens, first.

`sort` checks the settings before loading, and refuses:
- a `start` that isn't a permutation of `0..snapshots.len()`;
- `phases: Some(_)` together with a `skip` other than the default:
  the list already says which phases run.

### S2 — The legacy order

With `phases: None`, the steps are, as today:
- `BuildTime` unless `skip.build_time`;
- `Hints` if `order_hints`;
- `Containment` unless `skip.containment`;
- `Interleaving` unless `skip.interleaving`.

The reports keep their present shape: one per phase, a skipped phase
reported as skipped (0451 S1). This is the acceptance case: G3.

### S3 — The starting order

After loading, the order is the load order (identity byte order). With
`start`, it is `start`, adopted as `score` adopts a given order (0507
S1), with the same code.

Each step then works from the order the previous one left:
- **`BuildTime`** is a stable sort, so where build times are equal, it
  keeps the order it finds: the start's, or the last phase's. Listed
  first after a given start, it orders by date and lets the start
  break the ties.
- **Not listing it** keeps the start as is, load or given. Started from
  the load order, a run then inherits whatever the identities say about
  versions (Background).

Not listing `build-time` takes the dates out of the order, not out of
the graph. Phase 3 still compares only the pairs of instances whose
build times are within `Settings::window` (design.md, phase 3), and
that holds whatever the list. A run truly without dates needs a store
whose build times are equal, as `score` notes for an undated set (0507
S1).

### S4 — Steps listed in any order, and repeated

Any sequence of steps is allowed, repeats included, and so is the
empty one: `phases: Some(vec![])` runs nothing, and the order returned
is the start. With `start`, that is the given order adopted as it is,
the shortest way to a history in an order computed outside the tool
(S6, `--phase none`).
- **`BuildTime`** re-sorts by date, stably, wherever it is listed.
- **`Containment` and `Interleaving`** each run their greedy search from
  the current order. Listed twice, the second run starts where the
  first stopped. The graph is built once and kept (S5).
- **`Hints`** places the revealed snapshots from the current order, as
  phase 2 does today (`design.md`): groups packed around their
  centroids, then placed between settled anchors. Its barriers bind
  every step listed **after** it, and none listed before it. Listed
  twice, the second placing runs within the first's barriers. Without
  `Hints` in the list, there are no barriers.

`order_hints` is not read when `phases` is given: listing `Hints` is the
switch.

### S5 — Reports

The first report is the starting order, `Phase::Load` as today, with
`start: true` when the order was given. Then one report per step, in
the order run, a repeated step reported each time. Each carries:
- the moves;
- the comparisons (the containment step that built the graph only);
- the tau;
- both scores of the order the step leaves.

The edge score needs phase 3's graph. It is built before the first
step, as today (0507 S3), when:
- a `Containment` step is listed;
- or `score_edges` is set.

Otherwise the reports carry no edge score, as a run skipping phase 3
does today. The graph is phase 3's main cost on a large store: one
comparison per pair of a file's different versions within the window.
That is why it is a setting.

With `phases: Some(_)`, no report says "skipped": an unlisted step
isn't run, and isn't reported.

### S6 — The command line: `settle --phase` and `--start`

`git seriate settle`, and `git seriate-fdp settle`, which is the same
command line with the protobuf plugins:

- **`--phase NAME`**, repeatable. `NAME` is one of `build-time`,
  `hints`, `containment`, `interleaving`. The list, in the order given,
  is `Settings::phases`. Absent: `None`, the legacy order.
  `--phase none`, alone, is the empty list (S4). Listed with any other
  name, it is refused.
- **`--start FILE`**: the identities, oldest first, one per line;
  blank lines and lines beginning with `#` ignored, as `score --from`.
  For each lineage settled, the sort starts from the subsequence of
  the file naming that lineage's snapshots being sorted. `settle`
  refuses:
  - a snapshot being sorted that the file doesn't name, naming them;
  - an identity named twice.

  Identities the file names that aren't being sorted are ignored, and
  their count is said on standard error: an older snapshot kept below
  the cutoff, another lineage's, or one not in the history. One file
  can then serve several runs.
- **`--stats`** sets `score_edges`, so that the phase lines it prints
  carry both scores (S5). Without `--stats`, nothing builds the graph
  for a report that isn't printed.

`--stats` names the steps as it does today, "phase 1 build time" to
"phase 4 interleaving", one line per step run, in the order run. In a
run with `--phase` or `--start`, the first line is the starting order,
"start: load order" or "start: given order", with its scores. A legacy
run prints what it printed before.

A start that doesn't name a snapshot of one lineage is refused before
any lineage is written. `settle` settles lineages one after another,
each writing its branch. So, when a start is given and the run writes,
it first makes a dry run with no phase: which snapshots each lineage
sorts is decided before its sort, so that pass refuses exactly as the
run would, at the cost of no comparison.

- **`--order-out FILE`** writes the order the sort returned: the
  identities, oldest first, one per line, in `--start`'s format, each
  lineage's under a line `# lineage NAME`. `-` is standard output.
  - It works with `--dry-run`, so a measurement needs no commit: what
    the history would hold is in the file.
  - Given back as `--start` with `--phase none`, it reproduces that
    order.
  - It lists the snapshots sorted. The history below the cutoff is
    `score`'s to read.

Nothing else in `settle` changes: the cutoff, the lineages, the plan
and the commits work on the order the sort returns.

### S7 — A history written by a non-default sort says so

When `settle` writes the history's record (`refs/seriate/histories/
<history>`, spec 0505's record), and `--phase` or `--start` was given,
the record's message carries, beside `backups:`, two information lines:

    sort phases: build-time, interleaving, containment
    sort start: given, sha256 <the start file's SHA-256>

- `sort phases: none` stands for the empty list.
- `sort start: load` is written when only `--phase` was given.
- A default run writes neither line, so a record without them was made
  by the legacy sort.

The marks go on that record only. A later default `settle` that
rewrites part of the history writes a record without them, and the
previous records remain its parents. So the history's records tell, run
by run, how each rewrite was sorted. Nothing reads these lines; they
are for the reader, and for `advise` once 0506 step 2 says how a
placement records how it was decided.

## Alternatives considered

- **Skip options** (`--skip containment`). They choose what runs but
  not in what order, so they can't express "interleaving before
  containment", or a repeat. A list does both, with nothing extra to
  learn. `Settings::skip` stays, for the legacy order and the library
  callers that use it.
- **`given` as a phase name** (`--phase given`). The given order isn't
  a step: it needs a file, can only come first, and can't repeat. As a
  phase name, it would need all three as exceptions to the list's
  rules.
- **Placing the snapshots the start file doesn't name** (at the end, or
  in load order). That would hide a mistake in the file, and the load
  order is the leak `--start` is there to avoid. A refusal, naming
  them, costs the caller one line per snapshot.
- **Always building the graph,** so that every report carries the edge
  score. That pays phase 3's comparisons on a run that never reads them.
- **Refusing `hints` after another step.** The placing algorithm works
  from any order, and the barriers' scope, the steps after it, is one
  rule. A refusal would only forbid a measurement.

## Test plan

In `seriation/src/tests.rs`, on the generator's corpora:

1. `legacy_order_unchanged`: `phases: None` gives today's order and
   reports, the skips and `order_hints` included. The existing tests
   pass unchanged.
2. `the_legacy_list_is_the_legacy_order`: `[BuildTime, Containment,
   Interleaving]` gives the legacy order, with the same scores.
3. `a_list_without_containment_is_the_skip`: `[BuildTime,
   Interleaving]` gives the same order as `skip.containment`.
4. `interleaving_then_containment`: runs and reports in that order,
   each report with both scores.
5. `a_repeated_step_runs_again`: `[Containment, Interleaving,
   Containment]`, three reports, the graph built once (comparisons
   counted on the first only).
6. `a_given_start_is_kept_without_build_time`: `start` set and
   `[Interleaving]`: the search starts from `start`. On a corpus where
   no move improves the straddle count, the order returned is `start`.
6a. `two_starts_two_tie_orders`: the leak is closed, not moved. Take
    one corpus holding snapshots that nothing but their identity
    separates (equal build times, the same items), and two starts that
    differ only by exchanging such snapshots. Run `[BuildTime,
    Containment, Interleaving]` from each. The two results are the same
    order with those snapshots exchanged as the starts exchange them:
    past loading, the sort reads positions, never identities (but for
    `reveal_percent`, which only phase 2 reads), so among ties the
    result follows the start.
6b. `an_empty_list_returns_the_start`: `phases: Some(vec![])` with a
    `start` returns `start`, with the starting order's report alone.
6c. `a_given_start_is_the_same_run_as_salted_identities`: on five
    undated corpora, the identities salted and sorted from their load
    order, and the original identities started from that same order,
    give the same order, snapshot for snapshot. Past loading, nothing
    reads the load index (added after seriate-tuto's comparison of the
    two, 0008 S49; checked first on 50 corpora).
7. `build_time_breaks_ties_by_the_start`: equal build times keep the
   given order.
8. `hints_bind_only_the_steps_after_them`: barriers hold after `Hints`,
   and a step before it moves revealed snapshots freely.
9. `bad_settings_are_refused`: a start that isn't a permutation, and a
   list together with a `skip`.
10. `score_edges_reports_the_edge_score`: `[BuildTime, Interleaving]`
    with `score_edges`, every report with an edge score.

In `git-seriate/tests/`:

11. `settle_phase_and_start`: `--phase` and `--start` on a small store
    of two lineages. Each lineage starts from its own subsequence, an
    unnamed snapshot is refused by name, and identities not being
    sorted are counted.
11a. `settle_order_out_round_trips`: `--dry-run --order-out` writes the
     order and commits nothing. That file as `--start`, with `--phase
     none`, gives a history in that order.
11b. `the_record_says_how_it_was_sorted`: a run with `--phase` and
     `--start` writes both `sort` lines in the record. A later default
     run writes neither, and the earlier record stays its parent.
12. `settle_without_the_options_is_unchanged`: the existing settle tests
    pass unchanged.

## Measured outcome

- **Tests:**
  - `seriation`: 37 tests pass, the 11 of this spec's plan among them
    (tests 2 to 10, with 6a and 6b), and the 26 that were there before,
    unchanged: the legacy path's order and reports are as they were
    (G3).
  - `git-seriate/tests/phases.rs`: tests 11, 11a and 11b pass, and every
    other `git-seriate` test passes unchanged (test 12).
  - `scripts/check` passes.
- **The tie leak is closed:** test 6a holds on a corpus of 20 snapshots
  and their 20 twins. Two starts differing only by exchanging twins give
  the same order with the twins exchanged, so among ties the result
  follows the start, not the identities.
- **Phase 1's count:** "positions changed" counted the positions not
  holding their load index, which assumed the load order as the start.
  It now counts against the order the phase found. That is the same
  count in the legacy order, and the right one from a given start.
- **Found on the way: phase 2 doesn't always sort.** Listed after
  interleaving (test 8's third case), its placing left two pairs of hints
  in the wrong order. It fails as often in the legacy order, with hints
  on: in 173 of 200 corpora. Spec 0511 traces it and fixes it at the
  source: a group moves as one block, never inside another's. Test 8 now
  asserts that `hints` leaves every hint in order.
