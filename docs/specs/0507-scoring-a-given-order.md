<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0507 — scoring a given order with the sort's own code

Status: implemented
Implemented in: 2026-11-29
App: seriation, git-seriate
Refs: docs/specs/0451-seriation-the-sort-as-a-library.md (the sort, its
        phases and its report, `PhaseReport`),
        docs/seriation/scores.md (the edge score and the straddle count),
        docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (S2 step 2: today's starting order; G6: a new default tested on
        corpora with a known order);
      seriate-tuto `docs/specs/0008-lineage-policies.md` (the "search
        or objective" diagnostic this serves)

## Background

The sort is two greedy searches, each improving its own score from
where the last left off:
- **phase 3** maximizes the edge score: the negated number of
  containment edges the order contradicts. The graph has an edge for
  each pair of a file's instances whose build times are at most
  `Settings::window` apart (30 days), directed by the comparator, and
  one each way for equal versions, which therefore cost 1 whatever the
  order;
- **phase 4** maximizes the negated straddle count, unconstrained by the
  edge score.

The result is a local optimum of the straddle count, reached from a
local optimum of the edge score, reached from the starting order.
Without dates (one build time for all) the result depends on that
starting order. On seriate-tuto's bench, four orders of the same states'
identities give precisions of 0.773 to 0.821 (0506, Measurements).

Whether that is the search's fault or the objective's can only be told
by scoring the known order itself, with the same code the search uses:
- if the known order scores better than every run, the search fails, and
  restarts or a better start will help;
- if runs score as well as the known order or better, the objective
  can't tell the known order from the others, and only new evidence will
  help (0506 G7).

Nothing scores an order today without searching:
- `settle --stats` prints the edge score only from phase 3 on, after the
  search has moved things, because the graph is built in phase 3;
- the straddle count is printed only after phases 3 and 4.

A reimplementation outside the tool would leave the comparison open to
small differences. A downstream that measured from the store found that
differently rendered blobs of the same bytes inflated its straddle count
from 0.3 % to 4.5 % (0506 S3).

## Goals

- **G1.** Score a given order with the sort's own code: the edge score,
  the straddle count, and tau against the order hints, with no search,
  nothing moved and nothing written.
- **G2.** The scores of every phase in `settle --stats`, phases 1 and 2
  included.
- **G3.** Generic. Scoring a known order, another tool's order or a
  history's previous order; regression tests of the objective; a
  downstream checking its revision order against what `settle` prefers.

## Non-goals

- **N1. Any change to the sort,** its defaults or its output. G2 builds
  the graph earlier; the graph doesn't depend on the order, so every
  result stays byte for byte the same.
- **N2. A starting order given by the caller** (0506 S2 step 2): that
  step's spec. This one only reads scores.
- **N3. Precision against a partial known order.** The caller has the
  known order, and the tool doesn't. G1 prints the scores and tau
  against the order hints; a caller who sets each snapshot's
  `order_hint` to its known rank gets tau as that measure.
- **N4. Enumerating linear extensions** of a partial order: the caller
  gives each extension as an order and scores it.

## Specification

- **S1. In the library, `seriation::score`:** given the same arguments
  as `sort`, it takes the snapshots in the order passed. It loads them,
  builds the phase 3 graph (`build_edges`, with `Settings::window`), and
  returns:
  - **`edge_score`:** the order's edge score;
  - **`interleaving_score`:** the order's negated straddle count, as
    `Untangle::score` computes it;
  - **`tau`:** Kendall's tau against the order hints, as in
    `PhaseReport`;
  - **`comparisons` and `signals`:** the graph's, as phase 3 reports
    them.

  It runs no phase 1 (whose stable sort would move the given order), no
  phase 2, and no search. The order passed is the order scored.

  The graph depends on the build times only through the window: two
  instances of a file are compared when their build times are at most
  `window` apart, whatever their order. So scoring an undated set, one
  build time for all, compares every pair of each file's instances. The
  scores don't depend on the snapshots' identities either, only on their
  order and their contents.
- **S2. `git seriate score`,** read-only. It prepares the snapshots as
  `settle` does (the same kit, the same canonical items, so the rendering
  is one), and then:
  - **`score IDENTITY…`** scores the snapshots named, in the order
    named;
  - **`score --from FILE`** does the same with one identity per line,
    blank lines and `#` lines ignored;
  - **`score [--into HISTORY] [--lineage L]`** scores each lineage's
    branch as it stands, in its order, or lineage `L` alone: the history
    `--into` names, else the current branch's, as for `settle`. Its
    snapshot commits are scored, from the walk `settle --no-cutoff` would
    re-sort, and its manual commits skipped; where the walk stops, its
    warning is printed on standard error.

  The output is one line per order scored: `snapshots` (the number
  scored, so that a script can check that none was dropped),
  `edge_score`, `interleaving_score`, `tau`, `comparisons` and `signals`,
  as `key=value` on standard output, preceded by the lineage's branch
  (`main/default`) when a history is scored. The same order scored twice
  gives the same line. It
  ends with exit 0, and writes nothing to the repository. An identity
  that isn't a snapshot is refused, as `settle` refuses it. An identity
  named twice is refused too, since an order holds a snapshot once.
- **S3. `settle --stats`, every phase scored:** the graph is built
  before phase 1, so each phase's line in `--stats` carries the edge
  score of the order after that phase, and the interleaving score is
  computed after phases 1 and 2 as after 3 and 4. Phase 3's comparisons
  and signals are reported as today. In `seriation::sort`, building the
  graph moves before phase 1, and `PhaseReport.interleaving_score` is
  filled for every phase.
- **S4. One code path.** `score` and the search call the same functions,
  `edge_score` and `Untangle::score`. A test checks that `score` on the
  order `sort` returns gives the scores `sort` reports for its last
  phase.

## Alternatives considered

- **`settle --score-only`.** `settle` decides the candidates, the cutoff
  and the region, rewrites a branch, and prints its own report; a mode
  of it that does none of these would be a different command behind the
  same name. `score` reuses its preparation, not its interface.
- **Scores after phases 1 and 2 only (S3 alone).** This scores any order
  the caller can make phase 1 produce, which means build times invented
  for the purpose. That changes the window, and so the graph being
  scored. S1 scores the order as given, with the snapshots' own times.
- **The score in a script, outside the tool.** Ruled out by Background:
  a reimplementation is the comparison it means to check.

## Test plan

1. `score_of_sorts_result_is_sorts_last_score` (S4): on the synthetic
   generator's corpora, `score` on `sort`'s order equals the last
   phase's edge and interleaving scores.
2. `score_keeps_the_order_given`: two orders of the same snapshots give
   their own scores, by hand on a toy of three snapshots, one file in
   versions A, B, A: the order A, B, A has one straddle, and A, A, B has
   none.
3. `score_runs_no_phase_1`: snapshots given against their build times
   are scored as given, not as sorted.
4. `stats_scores_every_phase` (S3): `settle --stats` prints an edge
   score on phases 1 and 2, and the result is unchanged (the history
   byte for byte against today's on the existing settle tests).
5. `score_does_not_depend_on_identities`: the same contents under other
   identities, in the same order, score the same. Undated, `settle`'s
   result depends on the identities' byte order, its starting order;
   the score must not, or it can't separate the search from the
   objective.
6. `score_into_equals_settles_last_stats`: at the command line,
   `score --into` on a lineage just settled prints the edge and
   interleaving scores `settle --stats` printed for its last phase. This
   covers the preparation (kit, canonical items), which test 1 doesn't.
7. `score_is_deterministic`: the same order scored twice, in two
   processes, prints the same line.
8. `score_into_scores_each_lineage`: a history with two lineages, one
   line each; with `--lineage`, one.
9. `score_refuses_a_non_snapshot_and_a_repeat`.
10. `score_writes_nothing`: refs and objects unchanged.
11. `score_counts_the_snapshots_scored`: `snapshots=` equals the
    identities given.

## Measured outcome

- **Nothing the sort returns changed.** The corpora test, which checks
  the order against the earlier implementation's, passes unchanged, and
  so do all of git-seriate's tests but the one line S3 meant to change:
  `--stats`' phase 1 line now ends `; edge score …; interleaving score
  …`.
- **The starting order, for the record:** the sort loads its snapshots
  in their identities' byte order whatever order they are passed in
  (`SortState::load`), and phase 1's sort is stable. So `score` puts
  each snapshot back where it was passed after loading, and undated
  `settle` starts from the identities' order, not from the history's.
- **Test 6 is per lineage,** as written. Test 1 holds on three of the
  generator's corpora; tests 2, 3 and 5 on the toy by hand, in the
  library and at the command line.
- **Not done:** the tutorial's `settle --stats` example
  (`docs/git-seriate/tutorial.md`) still shows phase 1's line without
  its scores. Its racks' contents are not in the tree, so its output
  can't be regenerated, only guessed.
