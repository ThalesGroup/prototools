<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0518 — the highs phase's verdicts per file, as an export

Status: implemented
Implemented in: 2026-12-02
App: seriation, git-seriate
Refs: docs/specs/0516-the-exact-phase-and-highs-linked-always.md (S2:
        the verdicts per pair),
      docs/specs/0517-dominance-arrows-in-the-highs-phase.md (S14:
        `--highs-arrows-out`; S15: the lopsided pairs)

## Background

The phase's arrows (`--highs-arrows-out`) give each pair's support, but
not which files make it, nor which files run the other way. To classify
the pairs with files both ways on its corpus, a downstream user
reimplemented both comparators in scripts and checked them against our
counts. An export of the tool's own verdicts would let such analyses
use those verdicts instead.

Every pair of snapshots times every differing file can run to hundreds
of millions of lines on a large bench. The pairs with files both ways
are the ones analyses ask about, and 0517 S15 counts them already.

## Goals

- **G1.** For each snapshot pair with files both ways, every file the
  comparator compared for it, with its verdict, from the tool itself.

## Non-goals

- **N1. No export of the other pairs.** Their files all agree, and the
  arrows file has their support.
- **N2. No dominance verdicts per module.** Dominance has no "both
  ways" at module level beyond the contradictions 0517 already lists.
  If wanted, a later amendment.
- **N3. No comparator for the export alone.** It would compare every
  file twice. Two runs, one with `--comparator text`, give both
  comparators' verdicts, and S4 makes them cover the same pairs.

## Specification

- **S1. `Settings.exact_verdicts: bool`.** When set, `verdicts` keeps
  each comparison's `(file, a, b, verdict)`, `a` and `b` being sids with
  `a < b`, and the verdict `a-first`, `b-first` or `incomparable`. Equal
  contents are not kept. At the end, only the pairs with both `a-first`
  and `b-first` files stay (snapshot level, before units), in
  `ExactReport.verdict_list`. The memory is 16 bytes per comparison
  kept; `--stats`' "files compared" line gives the count beforehand.
- **S2. `settle --highs-verdicts-out FILE`** (`-` for standard output),
  each lineage's lines under `# lineage NAME`, one line per file per
  pair, tab-separated: the two identities in identity order (`a`, then
  `b`), the file's path, and the verdict. A header line names the columns. Like `--highs-arrows-out`,
  it names identities and paths, so it is for whoever runs the tool on
  their own corpus.
- **S3. The pairs are in identity order, the files in path order,** so
  the file is the same for any thread count (0519, once built).
- **S4. `settle --highs-verdicts-pairs FILE`** restricts the export to
  the snapshot pairs a `--highs-arrows-out` file names: each arrow's
  from and to, a block's members taken one by one, in each lineage.
  The pairs are read before the comparisons, and only theirs are
  kept, so the memory is bounded by them. Each lineage takes the pairs
  it holds both snapshots of. The pairs no lineage sorted together are
  counted and reported as ignored, as `--start` does with identities,
  since that is known only once every lineage has run. Without it,
  S1's rule (pairs both ways) applies; with it, every named pair is
  listed, both ways or not.

## Alternatives considered

- **Two passes, no memory held:** a first pass finding the pairs both
  ways, a second comparing their files again. It doubles the run's
  time. The user chose memory over time without knowing how large
  real corpora get: **this choice may be revisited** once a run's
  "files compared" count shows the memory a large corpus would need.
- **Every pair, every file.** Size, as above.
- **Counting only (no paths).** 0517 S15 does that. The ask is to see
  which files.

## Test plan

1. `verdict_list_keeps_pairs_both_ways`: a generated corpus with one
   pair both ways and one pair one way: only the first is listed, with
   its files and their verdicts, incomparable ones included.
2. `highs_verdicts_out_writes_paths` (git seriate): end to end, the
   header, the lineage line, and the paths.
3. `highs_verdicts_pairs_restricts`: an arrows file naming pairs one
   way gives those pairs alone; a pair with an unknown identity is
   reported as ignored.

## Measured outcome

2026-12-02. Tests pass: `verdict_list_keeps_pairs_both_ways` and
`verdict_list_of_named_pairs` in `seriation/src/tests.rs` (test 1, and
S4 in the library, a pair naming a missing snapshot refused as a
settings error); `highs_verdicts_out_writes_paths` and
`highs_verdicts_pairs_restricts` in `git-seriate/tests/highs.rs`. No
corpus measured.
