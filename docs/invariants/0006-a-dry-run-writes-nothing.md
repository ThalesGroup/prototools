<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0006 — a dry run writes nothing, and the server writes nothing

Spec: docs/specs/0555-server-read-only-parity.md

## The guarantee

- Every `git seriate` and `git seriate-fdp` command run with `--dry-run`
  leaves the store as it was: its refs, its objects, its configuration,
  every file under its directory.
- A dry run signs nothing (spec 0555 D5): on a store set to sign, it
  asks no passphrase and runs no `ssh-keygen`.
- No tool of prototools-mcp changes a file under its roots or a store.
  The store tools that preview a command run it as a dry run, always:
  they take no `dry_run` argument.

## Why it matters

The server lets an agent see what `settle`, `forget` or `prune` would
do, and leaves the doing to the operator (spec 0555 G2). That holds
only if a dry run is truly one. The commands build their new commits in
an in-memory object store under `--dry-run` (`with_object_memory`): a
change that wrote through the repository instead would go unnoticed,
since the output would be the same.

## Regression tests

- `git-seriate-fdp/tests/dry_runs.rs`, `a_dry_run_writes_nothing`: each
  command with `--dry-run` (`settle`, with and without `--verify-canon`,
  `forget`, `prune` by glob and `--all`, `compact`, `lineage set`,
  `lineage unset`, `migrate`) on a store with a history and a snapshot
  not yet settled; the store's directory compared, byte for byte, after
  each.
- `git-seriate-fdp/tests/dry_runs.rs`, `a_dry_run_signs_nothing`: the
  same on a store set to sign with a key that isn't there, with no agent
  and no askpass; a real `settle` there fails, so signing is in force.
- `prototools-mcp/tests/server.rs`,
  `store_tools_answer_and_write_nothing`: every store tool on such a
  store, then the same comparison.
