<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0539 — each pair of versions compared once per file

Status: implemented
Implemented in: 2026-12-05
App: seriation (git-seriate, git-seriate-fdp)
Refs: docs/specs/0470-git-seriate-a-re-sort-reads-what-it-needs.md (S3:
        a version fetched only when a pair within the window names it),
      docs/specs/0512-an-element-wise-comparator-for-descriptors.md (S4:
        the comparator told when a file is done),
      docs/specs/0516-the-exact-phase-and-highs-linked-always.md (S2: the
        verdicts per pair of instances),
      seriate-tuto's observation of 2026-12-05 (800 to 850 s per sort,
        six at a time)

## Background

Both comparison loops, the containment phase's (`SortState::build_edges`)
and the highs phase's (`exact::verdicts`), call the comparator once per
pair of *instances* of a file whose versions differ. A file in every
snapshot in few versions is compared over and over: on a downstream
store of 897 snapshots, 15.1 million calls for 2,902 distinct pairs of
versions (`google/protobuf/descriptor.pb`: 897 instances, 13 versions,
359,023 calls for 78 pairs). A highs sort there took 523 s alone; a
profile of it put 82 % in SHA-256 (the element comparator keys its cache
by a digest of the bytes, taken on every call) and about 7 % in
comparing element sets; the exact search took under 4 s.

A comparison depends on the two versions' bytes only, and a version's
bytes are the same for each instance: its answer can be reused for every
pair of instances holding that pair of versions.

## Goals

- **G1.** Each ordered pair of distinct versions of a file is compared at
  most once per sort phase.
- **G2.** Nothing a sort outputs changes: orders, arrows, verdicts,
  stats (the counts of pairs compared stay counts of pairs of
  instances), byte for byte.

## Non-goals

- **N1.** Keeping comparisons, or the graph, across runs (a cache in
  the store): with G1, the graph takes seconds to build; a stored one
  would need a format and rules for when it is stale (store,
  comparator, schema, window, sources).
- **N2.** Changing the element comparator's cache key: G1 leaves it a few
  thousand digests per sort.
- **N3.** Assuming a comparator symmetric: the answer for `(a, b)` is not
  derived from `(b, a)`'s.

## Specification

- **S1. One file's versions** (`seriation::versions::FileVersions`,
  crate-private): for one file, the bytes of each version fetched, when
  a comparison first needs it, once (0470 S3 unchanged), and the
  comparator's answer for each ordered pair of versions, computed on
  first use. Dropped before the next file, as the bytes are today.
- **S2. Both loops use it**, keeping their order of iteration over pairs
  of instances, their window and producer filters, and their counts.
  The comparator is still told when each file is done (0512 S4).
- **S3. The `Comparator` trait's doc** says it is called once per
  ordered pair of distinct versions of a file and phase, so that a
  comparator's own counters (`unreadable`) read as they do today for
  the two we have (each counts per version read, not per call).

## Alternatives considered

- **Key the element comparator's cache by version id:** removes the
  SHA-256 but still compares element sets 15 million times (about 7 %
  of today's time), and helps that comparator only.
- **Group instances by version and compare per group:** the same number
  of comparisons as S1, but a different order of iteration, which the
  containment phase's edge list depends on (S2).

## Test plan

1. A history whose files have few versions and many instances, sorted by
   the legacy phases and by the highs phase: a counting comparator is
   called once per ordered pair of distinct versions, fewer times than
   there are pairs of instances, and the phase's `comparisons` still
   counts every pair of instances.
2. Every existing test of seriation, git-seriate and git-seriate-fdp
   passes unchanged.
3. Measured on the downstream store above: `settle --dry-run --no-cutoff
   --phase highs --window none --highs-sources containment,deps`, before
   and after, output byte for byte the same, both times recorded.

## Measured outcome

2026-12-05, x86_64-linux, quick profile, the host otherwise idle, each
run alone.

- `seriation/src/versions.rs` (`FileVersions`), used by
  `SortState::build_edges` and `exact::verdicts`; the `Comparator` and
  `PhaseReport::comparisons` docs say what is asked and what is counted.
- Test: `each_pair_of_versions_is_compared_once` (seriation). Every
  other test of seriation, git-seriate and git-seriate-fdp passes
  unchanged.
- The downstream store of 897 snapshots, `settle --dry-run --no-cutoff
  --phase highs --window none --highs-sources containment,deps --stats
  --highs-arrows-out FILE`: **523 s before (96c4d3fb), 23 s after.** The
  order and the arrows file byte for byte the same; the stats the same
  but for elapsed times (15,117,336 pairs compared both times).
