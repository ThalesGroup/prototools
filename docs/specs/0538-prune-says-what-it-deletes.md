<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0538 — prune says what it deletes: a glob or `--all`, a dry run, the help corrected

Status: implemented
Implemented in: 2026-12-05
App: git-seriate
Refs: docs/specs/0537-commands-as-library-functions-part-two.md (N4, the
        finding; S2, `Prune::All` and `Prune::Glob`),
      docs/specs/0497-forget-a-snapshot-and-prune-instead-of-drop.md (`prune`,
        formerly `drop`),
      docs/specs/0500-a-snapshot-met-again.md (S5: raw forms lost by design,
        said),
      Fable's note of 2026-12-05 relaying the user's decision, confirmed by
        the user in this session; Fable's review (held or not, shown; the
        wording)

## Background

`git seriate prune` with no glob deletes every snapshot of the store,
held by a history or not (`store::to_prune`), while its help says "Delete
snapshots the history holds: it rebuilds one when it needs it". A
snapshot no history holds yet, extracted but not settled, is lost. There
is no dry run and no backup set. Found while writing 0537 (its N4); 0537
spelled the selection out in the library (`Prune::All`), not on the
command line. The glob is an option today, `--glob PATTERN`, not a
positional argument: requiring a selection changes nothing for a caller
that already gives one.

The user's decision (2026-12-05): refuse a bare `prune`, a glob or `--all`
required; add a dry run; correct the help. Not decided, and not done
here: a backup set for `prune`; treating snapshots a history holds apart.

## Goals

- **G1.** No `prune` deletes without saying what it selects: a glob, or
  `--all`.
- **G2.** What `prune` would delete can be seen first, and which of it is
  final: a snapshot no history holds cannot be rebuilt.
- **G3.** The help says what `prune` selects.

## Non-goals

- **N1.** A backup set for `prune` (as `forget` and `compact` take one):
  not decided.
- **N2.** Restricting `prune` to snapshots a history holds: not decided;
  `--all` keeps today's selection.

## Specification

- **S1. A selection is required.** `prune` (and `drop`, its deprecated
  alias) with neither `--glob` nor `--all` is refused, deleting nothing,
  failing as our other refusals do: `prune: say what to delete: --glob
  PATTERN, or --all for every snapshot of the store (held by a history
  or not; those held by none cannot be rebuilt). --dry-run lists them
  first.` `--glob` and `--all` conflict.
  `--all` is today's bare `prune`, `Prune::All` in the library (0537 S2).
- **S2. A dry run.** `--dry-run` deletes nothing, succeeds, and prints
  what the run would: `would delete IDENTITY` per snapshot, and the raw
  forms line with `would`. In the library, `PruneOptions::dry_run`, the
  outcome saying it was one (`PruneOutcome::dry_run`), as `forget`'s and
  `compact`'s do. With `--record-only`, it lists the record-only
  snapshots that would be deleted, as the real run deletes them.
- **S3. Held or not, shown.** For each snapshot deleted, or that would be,
  whether a history holds it, as data: `PruneOutcome::deleted` becomes
  rows, `PrunedRow { identity, held }`. In the text, in the dry run and
  the real run: a line of a snapshot no history holds says so (`would
  delete IDENTITY, held by no history` / `deleted IDENTITY, held by no
  history`), and a count ends the listing when any is: `N of the M
  snapshot(s) are held by no history and cannot be rebuilt` (`were` after
  the real run). This shows them; it does not treat them apart (N2).
- **S4. The help** says what `prune` selects: "Delete snapshots from the
  store: those matching --glob, or every one with --all, held by a
  history or not. A history rebuilds the snapshots it holds, without the
  raw forms it doesn't hold (spec 0500 S5); those held by none are lost.
  --dry-run lists them first." `--record-only` unchanged.
- **S5. A behavior change, announced.** A script running a bare `prune`
  now fails: said in the changelog and in the bump notes, as a change
  needing action (`--all` keeps today's behavior).

## Alternatives considered

- **Keep a bare `prune`, fix the help only:** the help would then say a
  bare `prune` empties the store, and the first slip still does it.
- **A bare `prune` deleting only what a history holds:** the safe meaning
  the help promised; a selection change not decided (N2).
- **A confirmation prompt:** no command of ours prompts, and a library
  function must not (0536).

## Test plan

1. A bare `prune` on a populated store: refused, failing, the message
   naming `--glob`, `--all` and `--dry-run`; nothing deleted. The same for
   `drop`.
2. `prune --all`: deletes what a bare `prune` deleted before this spec;
   `--glob` with `--all`: refused by the parser; `--glob PATTERN` alone:
   as today.
3. `--dry-run` with a glob and with `--all`: nothing deleted, success;
   its listing equals what the real run then deletes; the raw forms line
   said with `would`. With `--record-only`: the record-only ones listed,
   nothing deleted.
4. A store with one snapshot a history holds and one it doesn't (added,
   not settled): the dry run and the outcome mark the second (`held:
   false`, `held by no history`), the count reads 1 of 2; the real run
   the same, after the fact.
5. The library: `PruneOptions::dry_run` deletes nothing, its rows those of
   the real run; 0537's renderer test extended to `--dry-run`.
6. The help's text for `prune` says `--glob`, `--all`, held or not, the
   raw forms.

## Measured outcome

2026-12-05, x86_64-linux, quick profile.

- `git-seriate/src/cli.rs`: `prune` and `drop` share `PruneArgs`
  (`--glob` or `--all`, conflicting; `--record-only`; `--dry-run`), a bare
  call refused there with S1's message; the help as S4 says.
  `commands::prune`: `PruneOptions::dry_run`, `PrunedRow { identity, held
  }`, `PruneOutcome::dry_run` and `held_by_none()`; `meet::held_identities`
  (crate-private) says which snapshots a history holds. The renderer marks
  and counts as S3 says.
- Tests: `git-seriate/tests/prune.rs` (the bare call and `drop` refused,
  nothing deleted; `--glob` with `--all` refused by the parser; the dry
  run's listing equal to the run's, the snapshot no history holds marked
  and counted 1 of 3; `--record-only`; the library's dry run; the help).
  Every other test of git-seriate and git-seriate-fdp passes, four updated
  for the decided change: three ran a bare `prune` or `drop`, now `--all`;
  one checked `drop`'s exact output for snapshots no history holds, now
  marked.
- `docs/git-seriate/tutorial.md`: `prune --all --dry-run`, then `prune
  --all`.
