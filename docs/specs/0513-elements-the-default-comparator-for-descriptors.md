<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0513 — the element comparator, the default for descriptors

Status: implemented
Implemented in: 2026-12-01
App: git-seriate-fdp, git-seriate
Refs: docs/specs/0512-an-element-wise-comparator-for-descriptors.md (the
        comparator, its options, its record lines, its cost),
      docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (G6: a new default, on measurements, by the user's decision);
      seriate-tuto `docs/specs/0008-lineage-policies.md` S57 (R16, the
        measurements) and
        `stash/notes-for-tools/note-for-tools-2026-12-01-elements-the-default.md`
        (the user's decision, conveyed)

## Background

The user decided on 2026-12-01 that the element comparator (0512)
becomes what the sort uses for descriptors, by default, with the 30-day
window kept. The figures (seriate-tuto 0008 S57, R16, tools at
`1cfb0705`; 1,386 executables, ten seeds, dates ±30 days; pair
agreement, all scored pairs / same-line pairs):

| order | text | elements |
|---|---|---|
| dates, containment | 0.896 / 0.869 | 0.908 / 0.887 |
| the same, no window | 0.868 / 0.869 | 0.887 / 0.866 |
| dates, containment, interleaving (the legacy phases) | 0.906 / 0.853 | 0.917 / 0.863 |
| dates, interleaving, containment | 0.882 / 0.835 | 0.903 / 0.860 |

- **Containment alone after the dates:** elements gains 0.019 in 10 of
  10 seeds, text 0.007 in 8 of 10.
- **The legacy phases:** elements gains 0.010 over today's sort, in 10
  of 10 seeds.
- **Without dates:** 0.904 against 0.830.
- **Without the window,** both lose, at 11 to 13 times the run time:
  the window stays.
- **Cost:** none measurable (0512's outcome). No version unreadable.

## Goals

- **G1.** `git seriate-fdp` sorts with the element comparator unless
  told otherwise: `settle`, `score`, and the re-settling `forget` does.
- **G2.** `--comparator text` gives exactly today's sort.
- **G3.** A history says which comparator sorted each rewrite.
- **G4.** The generic `git seriate` is unchanged: `text` stays its
  default, its only comparator.

## Non-goals

- **N1.** 0512's open variants (extensions, oneofs, reserved names,
  renames): they stay as 0512 implements them.
- **N2.** The window's default: 30 days, unchanged.
- **N3.** Re-sorting histories already settled. A settle re-sorts only
  its settling window, as always. Older history keeps the order text
  gave it, and the records say so (S2).

## Specification

- **S1. The kit's default.** `git_seriate_fdp::kit` gives `ByElements`
  as `Kit::comparator`, and lists `LinesChars` among `Kit::comparators`.
  `--comparator text` selects it, as `--comparator elements` selected
  the other before. Nothing else in the command line changes.
- **S2. The record, unchanged in its rule.** The history's record writes
  `sort comparator: NAME` whenever the comparator isn't `text` (0512
  S6). So, from this spec on, every `git seriate-fdp settle` record says
  `sort comparator: elements`, and a record without the line was sorted
  with `text`, as every record written before was. A reader can tell,
  run by run, which comparator sorted each rewrite, with no new line.
- **S3. Acceptance** (seriate-tuto's suggestion): on 0008 S49's seed 0,
  both halves, the new default reproduces the order kept for
  `--comparator elements` at `1cfb0705` (the legacy phases), and
  `--comparator text` reproduces S49's order.

## Alternatives considered

- **A record line for every comparator, `text` included.** Records
  written before this spec have none, so a missing line would mean text
  in old records and nothing in new ones. Keeping 0512's rule makes a
  missing line mean text everywhere.
- **Changing the default in `seriation` itself.** The library knows no
  protobuf (0450 G1); the default is the front end's (0450 S2).
- **Waiting for a check on other corpora first.** The decision rests on
  one Go bench. Prototools' corpus (C++, no pins, exact dates) is the
  other corpus in use. Whether to check it before prototools bumps is
  for prototools and the user. `--comparator text` keeps today's sort
  available there either way.

## Test plan

1. `the_fdp_default_is_elements`: a `git seriate-fdp settle` with no
   `--comparator` directs a pair as the element comparator does, and
   writes `sort comparator: elements` in the record.
2. `text_is_still_selectable`: `--comparator text` gives the text
   comparator's graph, and writes no comparator line.
3. 0512's tests, adapted: an unknown name lists `elements, text`.
4. The generic `git seriate`'s tests pass unchanged (G4).
5. Seriate-tuto's acceptance (S3), on its bench, after the build.

## Measured outcome

- **Implemented as S1 says:** `git_seriate_fdp::kit` gives `ByElements`
  as the comparator, and `LinesChars` as the other.
- **Tests:** `git-seriate-fdp/tests/elements.rs`:
  - `the_fdp_default_is_elements_and_text_is_selectable` (tests 1 and
    2): a settle without `--comparator` writes
    `sort comparator: elements`, and `--comparator text` writes no
    comparator line;
  - 0512's command-line test lists `elements, text` (test 3).

  Every other test of `git-seriate-fdp` passes unchanged, and the
  generic `git seriate`'s too (test 4).
- **Seriate-tuto's acceptance (S3) passes** at `a9ea2b94`, on S49's
  seed 0, both halves (489 and 897 snapshots), the legacy phases:
  - the new default reproduces the order kept for `--comparator
    elements` at `1cfb0705`;
  - `--comparator text` reproduces S49's order at `a830e6d1`.

  Each reference was checked to come from its own build's binary.
