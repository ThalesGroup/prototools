<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0541 — advise: equally new duplicates, no move into a moved file, W3 read back

Status: implemented
Implemented in: 2026-12-05
App: git-seriate-fdp (advise)
Refs: docs/specs/0454-advise-what-a-history-of-descriptors-cannot-hold.md S3 (ties: no decision);
        docs/specs/0445-filter-fixups-move.md (moves: OLD pruned, importers re-pointed,
        not chained); docs/specs/0438-warning-codes-and-fail-on.md S1 (W3: a duplicate pruned,
        left to load order); docs/specs/0455-advise-report-what-the-build-said-and-advise-did-not-foresee.md (the report read back)

## Background

prototools built their database with `advise`'s `fixups.yaml`,
`advise --check` saying it was current, then protoback with `--fail-on
W3 --fail-on W26`. It failed on both (2026-12-05):

- **W3 ×4.** Files sharing symbols, all built at the same time (one
  build put one file under two or three paths). Equal ages give `advise`
  nothing to choose by: a tie, no decision (0454 S3), listed in
  `STATUS.md`. protoback prunes the one it loads second: W3. `advise
  --report` reads W19, W6, W4, W5 and W24 only, so the W3s are not tied
  to their ties.
- **W26 ×1.** Three files: T old; U newer, all of its symbols in T
  identically; C newer, sharing some of T's. `advise` decides group by
  group in path order: {U, T} gives the backward move `U: T`; {T, C}
  then the forward move `T: C`, which prunes the target of the first.
  protoback doesn't chain moves: W26. The guard skips a move *into* a
  file already pruned, not the pruning of a file already a target. With
  the groups the other way round, `U` would have stayed. A pure forward
  chain (A older than B older than C) has the same fault.

## Goals

- **G1.** `fixups.yaml` never holds a move into a file it prunes, in any
  order of the groups.
- **G2.** Equally new files with the same definitions are not a tie:
  keeping any one loses nothing.
- **G3.** `--report` reads W3 and attributes it to its tie.

## Non-goals

- **N1.** Ties of files that differ stay ties: which to keep is a
  person's call (0454 S3).
- **N2.** protoback keeps not chaining moves (0445): `advise` writes
  fixups that need no chaining.
- **N3.** No rule fitted to one corpus: the rules below hold for any
  files sharing symbols.

## Specification

- **S1. Newest first.** The groups of files sharing symbols (or an
  extension number) are decided in order of their newest file's age,
  newest first, then path order as before. A forward move's target is a
  group's newest file; a file pruned by a later group would have to be
  older than an earlier group's newest, so the pruning of a target can
  only come from a group decided earlier, which the guard sees: no
  forward chain.
- **S2. Backward moves last.** A backward move (newer X, all of its
  symbols in older T identically, T holding more) is decided after
  every group's forward decisions, on the files still kept. If T was
  pruned meanwhile, X stays: the other holder of its symbols is gone.
  If X is the target of forward moves, those are re-pointed to T, their
  comment saying so: T holds everything of X identically, so they lose
  nothing more. The same when T is in turn moved backward.
- **S3. Equally new duplicates.** In a group whose newest files are
  equally new: when they all have the same top-level definitions, one is
  kept, the shortest path then the first in path order, and each other
  moves onto it, kind `Duplicates` ("Identical files under several
  paths", in `fixups.yaml` and `STATUS.md`); the group's older files are
  then decided against the one kept, as before. Otherwise, a tie as
  before.
- **S4. The check.** After deciding, every move's target is a file kept;
  `advise` panics naming the move otherwise (a bug in S1–S3, not a
  condition of the input).
- **S5. W3 read back.** `--report` reads W3 (its `pruned` file) and
  attaches it to the tie holding that file, else to the file's first
  problem, else as `build` (not foreseen).

## Alternatives considered

- **Chain at the end, any move into a pruned file re-pointed to that
  file's own target:** for a forward move the final target may lack
  what the first held, and W24 follows; S2 re-points only behind a
  backward move, where nothing is lost.
- **Never prune a target, leaving the pair unresolved:** a W3 at build
  instead of a W26.
- **Drop a forward move into a file later moved backward:** the moved
  file then keeps its symbols beside the newer holder's: a W3.
- **Pick any one of an equal-age tie, identical or not:** loses
  whatever the dropped file had differently, unseen (N1).

## Test plan

1. `forward_chain_in_any_order` — A older than B older than C, groups
   {A, B} and {B, C}, under both path orders: `B: C`, and `A` moved to C
   or left, never `A: B`.
2. `backward_then_forward` — T, U ⊆ T identically, C newer sharing part
   of T, both path orders: `T: C`, no move of U.
3. `forward_into_a_backward_mover` — O older than X, X ⊆ T identically:
   `X: T`, and `O: T` with the re-pointing said.
4. `equally_new_duplicates` — two paths, same definitions, same time:
   one move onto the shorter path, no tie.
5. `tie_has_no_decision` — equally new, differing: a tie, as before
   (its two files made to differ: identical, they are now S3's case).
6. `w3_attaches_to_its_tie` — a report with a W3 on a tied file: under
   the tie, nothing unforeseen (advise's own pool lists the refusal too).

## Measured outcome

On the tests above. Not rerun on the reporting corpus here: prototools
rebuilds with `--fail-on W3 --fail-on W26` after `advise --out`. Whether
its three ties are S3's identical files is theirs to see in the new
`STATUS.md`; a tie of differing files stays one (N1).
