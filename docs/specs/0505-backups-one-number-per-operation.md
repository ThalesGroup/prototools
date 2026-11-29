<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0505 — backups, one number per operation

Status: implemented
Implemented in: 2026-11-29
App: git-seriate
Refs: docs/specs/0452-git-seriate-the-store-and-the-history.md (S5 step 7:
        the previous tip saved as `NAME-N`, the lowest `N` free; the
        checked-out hint), docs/specs/0497-forget-a-snapshot-and-prune-instead-of-drop.md
        (`forget` saves the previous tip the same way),
        docs/specs/0499-lineages-a-producer-s-snapshots-sorted-apart.md
        (a history as a branch per lineage; an emptied lineage's tip saved
        as `H/L-N`; `lineage set` accepting an identity a backup holds)

## Background

Each lineage that `settle`, `forget` or `compact` rewrites gets its previous
tip saved as the branch `H/<lineage>-N`, `N` the lowest number that lineage
doesn't use yet (`backup_name`, `history.rs`, and two copies of the same
loop, in `settle_with` and `compact_branch`). A lineage the command leaves
alone gets nothing. prototools reported, 2026-11-29, from one `settle` that
moved a set from `default` to `bundler`:

```
settled master/default: …; previous tip saved as master/default-2
settled master/bundler: …; previous tip saved as master/bundler-3
```

- **Nothing ties one operation's backups together.** `default-2` and
  `bundler-3` are one state of the history, which neither name says.
  Restoring it means finding, lineage by lineage, which backup came from
  which command.
- **A number says nothing about time.** A freed gap is reused, so `-1` can
  be newer than `-3`. prototools misread its own backups this way.
- **The names are ambiguous.** `H/foo-2` is a backup of `foo` or a lineage
  named `foo-2`; once `foo` is emptied, nothing tells.

## Goals

- **G1.** One operation's backups form one set, named by one number.
- **G2.** A higher number is a later state; deleting old sets changes
  nothing about the others.
- **G3.** A set is the whole history as it was before the operation:
  restoring it is one rule, every lineage `L` set to the set's `L`.
- **G4.** No name a backup takes can be read as a lineage's, or collide
  with one.

## Non-goals

- **N1. A `restore` command.** The rule of G3 is a loop over
  `git update-ref`; a command for it, perhaps from the history's record
  rather than from a set (which would also say whether the lineage
  statements go back with the tips), is a spec of its own, if needed.
- **N2. Moving existing `H/L-N` branches into the new namespace.** They
  stay what they are, branches, readable and deletable as before; nothing
  numbers new sets after them.
- **N3. Pruning old sets.** One `git update-ref --stdin` deletes a set
  (S9); a policy of how many to keep is the user's.
- **N4. `migrate`'s saved branch** (`refs/seriate/migrated/`, 0499 S4)
  stays: it isn't a history's state but a former layout's.
- **N5. `forget`'s records** (`refs/seriate/forgotten/<n>`, 0497) keep their
  own numbering: they hold the forgotten snapshots, not a history's state,
  and their `n` and a set's `N` are unrelated.

## Specification

- **S1. Where:** a set is `refs/seriate/backups/<history>/<N>/`, one ref
  per lineage, `refs/seriate/backups/<history>/<N>/<lineage>`, at that
  lineage's tip before the operation. A lineage name is one ref component
  (0499 S1) and `N` a decimal number, so no backup can be read as a
  lineage or collide with a branch (G4). Histories don't nest (their
  records' refs, `refs/seriate/histories/<history>`, would collide in git),
  so what is under `refs/seriate/backups/<history>/` is that history's.
- **S2. Which `N`:** one more than the highest decimal component under
  `refs/seriate/backups/<history>/`, 1 when there is none; a component
  that isn't a decimal number is ignored. Computed once per operation (G1,
  G2).
- **S3. What a set holds:** every lineage of the history as read at the
  operation's start, rewritten by it or not, emptied by it or not (G3). A
  lineage that didn't exist before the operation has no ref in the set:
  restoring the set deletes it.
- **S4. When:** the whole set is written before the first lineage branch
  the operation moves or deletes, each ref with `MustNotExist`. A second
  command taking the same `N` at the same time is refused before it moves
  anything, and an operation stopped halfway leaves a whole set. An
  operation that moves no branch writes no set and takes no number, nor
  does one on a history with no lineage yet (its first `settle`), whose
  set would be empty.
  `--dry-run` writes none, and says which `N` it would take and the
  lineages the set would hold, a check that the history is read as
  expected.
- **S5. Which commands:** `settle`, `forget` and `compact`, every path of
  them that moves or deletes a lineage branch. One function names and
  writes the set; `backup_name` and the two inline loops go.
- **S6. What is printed:** one line per operation, after the per-lineage
  lines, `previous tips saved as refs/seriate/backups/<history>/<N>/*`
  (with `--dry-run`, `would save previous tips as
  refs/seriate/backups/<history>/<N>/*: <lineage>, <lineage>, …`, the
  lineages in name order). The per-lineage
  lines lose their `; previous tip saved as …`, and an emptied lineage's
  line its `; its tip saved as …`. The checked-out note (0452 S5 step 7)
  names the lineage's ref in the set:
  `git read-tree -m -u refs/seriate/backups/<history>/<N>/<lineage> <branch>`.
- **S7. The history's record** (0499) written by the operation says the set
  in its message, a line `backups: refs/seriate/backups/<history>/<N>`, so
  that a record commit and its backups name each other. The record's tree
  is unchanged. The line is information, not a reference: the record is
  pushed and the set, by default, is not (S9), so on a server it names a
  ref that isn't there.
- **S8. Identities a backup holds:** `lineage set` and `unset` accept an
  identity held by a set as they accept one held by a branch
  (`known_identities`, `lineage.rs`, scans `refs/seriate/backups/` as well
  as the branches).
- **S9. Sharing:** a set is not pushed with the histories and records
  (0499 S5a) unless a refspec names it,
  `refs/seriate/backups/*:refs/seriate/backups/*`: a set is a local way
  back, holding commits a rewrite replaced. Deleting set `N` of
  history `H`:
  `git for-each-ref --format='delete %(refname)' refs/seriate/backups/H/N/ | git update-ref --stdin`.

## Alternatives considered

- **`H/L-N` with one `N` shared by every lineage** (prototools' first
  wording). Fixes G1 and G2, not G4: finding the highest `N` parses branch
  names, and `foo-2` stays ambiguous; it needs lineage names ending in
  `-<digits>` forbidden, a rule a statement would trip over.
- **Beside the lineages, `H/backup/N/L`.** Git can't hold `H/L` and
  `H/L/N` both (a ref is a file or a directory), so a backup can't sit
  under its lineage; beside it, `backup` becomes a reserved lineage name,
  and every set lands in `git branch` for good.
- **One ref per operation, at the history's record** (the record commit
  pins every tip). One ref instead of one per lineage, but restoring by
  hand means reading tips out of a tree, and restoring a record raises
  whether the statements go back too (N1). It can come with a `restore`
  command; S7 already ties the two.
- **The reflog, `H/L@{1}`, in the checked-out note.** Shorter, but a reflog
  can be off (`core.logAllRefUpdates`) or expired; the set's ref is always
  there.

## Test plan

In `git-seriate/tests/`, the expected refs and lines written by hand:

1. `one_settle_saves_every_lineage_under_one_number` — a `settle` moving a
   set from `default` to `bundler`, with a third lineage untouched: one set,
   three refs, each the lineage's tip before.
2. `the_number_follows_the_highest_not_a_gap` — sets 1 and 3 present, 2
   deleted: the next is 4.
3. `an_emptied_lineage_is_in_the_set` — `forget` of every snapshot of a
   lineage: the branch deleted, its tip in the set.
4. `a_lineage_created_by_the_operation_has_no_ref_in_the_set`.
5. `an_operation_that_moves_nothing_takes_no_number` — `settle` with
   nothing new, `compact` with nothing to drop.
6. `compact_and_forget_number_as_settle_does` — one sequence of the three,
   sets 1, 2, 3.
7. `dry_run_says_the_number_and_the_lineages_and_writes_no_set`.
8. `the_line_is_printed_once_per_operation`, and the checked-out note's
   command (replacing the `main/default-1` expectations in `settle.rs`,
   `forget.rs`, `compact.rs`, `lineage.rs`).
9. `the_record_names_its_set`.
10. `lineage_set_accepts_an_identity_only_a_set_holds`.

S4's refusal of two commands racing for one `N` rests on `MustNotExist`
and is not tested: a set written beforehand only raises the next `N`.

## Measured outcome

Implemented as written; `git-seriate/src/backups.rs` names, numbers and
writes a set, `settle`, `forget` and `compact` take it before their first
move. Two things the text left open, decided:

- **A dry run's "would move"** is the rewritten tip differing from the old
  one, computed in memory; it can name a set the real run, finding the
  same commits, would not take.
- **A set can be taken with no record written:** a `compact` that only
  drops a commit added to a branch by hand brings the branch back to the
  tip the record holds, so no record is due; the set still holds the tip
  before (`the_record_names_its_set` says so).

`known_identities` walks each distinct tip once: an unchanged lineage's ref
in every set is the same commit.
