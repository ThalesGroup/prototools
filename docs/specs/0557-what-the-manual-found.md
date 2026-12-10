<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0557 — what the manual found: seven fixes

Status: implemented
Implemented in: 2026-12-10
App: seriation; git-seriate, git-seriate-fdp; protolens; prototext;
        prototools-mcp; docs/seriation; docs/manual
Refs: docs/specs/0556-the-manual.md (its measured outcome lists these);
        docs/specs/0451-seriation-the-sort-as-a-library.md (the port that
        carried the mutual edges over, and its expected orders);
        docs/specs/0553-one-convention-for-the-command-lines-and-the-server.md
        (C6: no spec number in what a tool prints)

## Background

Writing the manual's guide ran every command on small fixtures and read
every output. Seven outputs were wrong or misleading. The user decided
they are bugs to fix before the manual is committed, so that the manual
shows the tools as they should be.

## Goals

- **G1.** Each of the seven behaves as the manual describes it.
- **G2.** No order the sort returns changes (F1), proven by the code and
  checked on recorded orders.

## Non-goals

- **N1.** Any other change to the sort.
- **N2.** Exit codes and option names: none changes.

## Specification

- **F1. Equal versions add no edge** (seriation, phase 3). Two instances
  of the same version within the window added an edge in each direction,
  carried over from the tool the sort was ported from, whose comment
  gives the intent: "co-equal: both could be older". For the edge score
  of one linear order the pair is neutral but costs a constant -1: in
  every order exactly one of the two disagrees. The search can't see it:
  a move's change (`probe`) and each snapshot's rank (`rank`) from the
  pair sum to 0, so the sort makes the same choices. Phase 4 reads
  version codes only, and no other phase reads the edges. Removing the
  pair:
  - leaves every order unchanged;
  - raises every reported edge score by the number of identical pairs
    within the window, so that 0 is the optimum, as
    `docs/seriation/scores.md` already says;
  - saves the pairs' memory and time: quadratic in the instances sharing
    a version, the common case.
  `docs/seriation/design.md` and `scores.md` are corrected.
- **F2. `kept` counts every commit left as it was** (the `settle` and
  `forget` reports, and `store_settle`'s `kept`). It counted only the
  unchanged commits above where the walk starts; the commits below the
  cutoff, untouched, were left out, so that forgetting the second of
  three snapshots read "kept 0, rewrote 1".
- **F3. A text export ends with a newline** (`protolens export` in the
  text and prototext formats, and the interface's `:extract` to a text
  file). The lines were joined with none, since protolens' first
  version; no reason is recorded, `encode` reads both the same, and no
  test relies on its absence. Binary formats are unchanged.
- **F4. `prototext decode --raw`'s help names `--db`,** the option's name
  since 0553, not `--descriptor-set`.
- **F5. `retention`'s summary cites no spec** (0553 C6, applied to output).
- **F6. `git seriate-fdp hints` needs no repository:** it reads only the
  files given, and refused to run outside one.
- **F7. The server's `findings` sweeps when the guess is refused,** as
  `protolens findings` does: with no `type` and a verdict `none` or
  `ambiguous`, every node is swept with no type at the root, and the
  result still gives the verdict.

## Measured outcome

- **F1, the orders:** seriation's corpora tests, whose orders are the
  original tool's, pass unchanged. 18 generated corpora (60 to 150
  snapshots; seeds 1 to 6; plain, noisy with hints missing, and 5
  snapshots per build), each settled by the e26bb306 build and by this
  one: 18 orders identical, byte for byte. On the 150-snapshot corpus
  every phase made the same moves (phase 3: 52, phase 4: 66), the
  interleaving scores were equal, and the edge score rose by 22,713 at
  every phase: 45,426 of the graph's 67,629 edges were equal pairs'.
- **F1, tuto:** its S70 sorts run the highs phase only, which reads no
  edge, so they can't differ; its stores were not read. Its `--stats`
  edge scores of legacy sorts rise by the constant from its next bump.
- **The manual,** regenerated: `score` 0 for the settled order, "kept 1"
  in `settle` and `forget`, the retention summary without a spec.

## Test plan

1. F1: seriation's corpora tests, whose orders are the original tool's
   (`*.expected.txt`), unchanged; a unit test that two equal instances
   add no edge and that the edge score of a set with only equal versions
   is 0; tuto's 40 acceptance orders and their arrows byte for byte the
   same (read from its stores, written nowhere).
2. F2: `forget --dry-run` of the second of three snapshots says "kept 1";
   the store tools' `kept` the same.
3. F3: an export ends with one newline, and still round-trips through
   `encode`.
4. F4, F5: the help and the summary, by their tests and the inventory.
5. F6: `hints` run outside any repository.
6. F7: the server's `findings` with a refused guess finds what
   `protolens findings` finds.
7. The manual's examples regenerated, and `manual-examples` passing.
