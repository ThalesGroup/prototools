<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0003 — a snapshot commit holds its items

App: git-seriate
Spec: docs/specs/0452-git-seriate-the-store-and-the-history.md (S5, S6),
      docs/specs/0501-compact-an-item-held-again-is-made-again.md (S4)

## The guarantee

In a history, a snapshot commit's tree holds, at each path its block's
`contents` lists, the bytes of that snapshot's item there, canonical:
the item as it was settled, whatever `compact` dropped before or after
it.

## Who relies on it

- **The meeting (0500):** a snapshot extracted again is compared with
  its history commit's tree.
- **A snapshot rebuilt from the history (0452):** `settle` remakes a
  snapshot the store lacks from its commit's items.
- **`advise` (0454):** a source holds the versions at its paths.
- **`compact` itself (0501 S1):** an item held is a version of the
  path, as the commit's tree has it.

## Why it holds

- `settle` writes a snapshot's items over its parent's tree
  (`settle_with`).
- `compact` at level 3 lists in a reduced commit only the items it still
  writes (`reduced: true`, `contents` what is left).
- `compact` at level 2 rebuilds each kept commit's tree from its parent's
  rebuilt one: a kept snapshot commit writes every item its block lists,
  where the rebuilt tree holds other bytes or none, owned by it or not
  (0501 S4). Without that, a held item whose first writer was dropped,
  owned by a later commit, was left out of the kept commit's tree, its
  block still listing it: found by a downstream, whose snapshots
  extracted again were refused by such commits.

## Regression test

`git-seriate/tests/compact.rs`: `a_kept_snapshot_still_holds_an_item_a_later_commit_owns`,
and every 0501 test checks, after compacting, each kept snapshot
commit's tree against its commit of before (`each_snapshot_holds_its_items`).
