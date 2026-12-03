<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0519 — the highs phase's comparisons in parallel

Status: draft (accepted by the user on 2026-12-02; not implemented)
App: seriation, git-seriate, git-seriate-fdp
Refs: docs/specs/0516-the-exact-phase-and-highs-linked-always.md (S2:
        the verdicts per pair),
      docs/specs/0512-an-element-wise-comparator-for-descriptors.md (S4:
        the comparator's cache per file)

## Background

The highs phase spends nearly all its time comparing each file's
versions pairwise (`exact.rs`, `verdicts`), on one thread. A downstream
corpus: about 1 minute with `elements` and 5 with `text`, at 99 % of
one CPU. seriate-tuto's open bench: about 100 s at 1,476 snapshots. The
work grows with the square of the snapshots per file.

The work is independent per file: each file's comparisons add counts to
the pairs of snapshots, and addition doesn't depend on order. Two things
stand in the way:
- `Contents::fetch` takes `&mut self`;
- a comparator keeps state per file in a `RefCell` (`ByElements`'s
  cache), so it is not `Sync`.

## Goals

- **G1.** The comparisons of different files run on several threads,
  with results identical to one thread's, whatever the thread count.
- **G2.** The thread count is bounded, and settable.

## Non-goals

- **N1. Phase 3 (containment, greedy) unchanged.** Its graph keeps an
  edge per judgment, in an order its search depends on. Parallelizing
  it needs its own spec.
- **N2. Fetching stays on one thread.** `Contents` is the caller's, and
  git object access isn't shared across threads here. Fetching's share
  of the time is measured (test 3). If it dominates, that's a later
  spec.
- **N3. No parallelism within one file.** Its comparator cache is per
  file. The largest file bounds the speedup; test 3 says by how much.

## Specification

- **S1. `Comparator::fork(&self) -> Option<Box<dyn Comparator + Send>>`**,
  a new method, by default `None`: a fresh comparator of the same kind
  and settings, with an empty cache. `LinesChars` and `ByElements`
  implement it. With `None`, the phase runs on one thread as today.
- **S2. `Settings.jobs: usize`, by default 1.** With more than 1 and a
  comparator that forks, `verdicts` runs as a pipeline:
  - the calling thread fetches each file's versions, in file order,
    as today;
  - it hands each file (its versions' bytes, its instances) to a pool
    of `jobs` workers, each with its own fork;
  - a worker compares that file's pairs, calls `end_file`, and returns
    its counts;
  - the calling thread adds them into the pair map.
  At most `2 × jobs` files are in flight, which bounds the memory held.
- **S3. Identical results.** The pair map, `comparisons`, `signals`,
  `incomparable`, `removed_by_producers` and `unreadable` (the sum over
  the forks) equal one thread's. Nothing in the phase may depend on the
  order in which files finish.
- **S4. `settle --jobs N`** sets `Settings.jobs`. The default is the
  CPUs available to the process, capped at 4. It is printed on the
  record line `sort highs: …`, as `jobs N`.
- **S5. Threads with `std::thread::scope`** and a bounded channel, no
  new dependency.

## Alternatives considered

- **rayon** (already in the workspace, for protoback). Its global pool
  and work stealing gain nothing on a pipeline fed by one fetching
  thread, and it would be a new dependency of `seriation`.
- **`Comparator: Sync`, one shared cache under a lock.** Every
  comparison would take the lock.
- **Default `jobs` = every CPU.** This machine is shared, and the
  results don't depend on it. 4 is the cap our builds use.

## Test plan

1. `verdicts_identical_across_jobs`: on generated corpora (0515's
   models), the phase's report and order for `jobs` 1, 2 and 7 are
   equal, `arrow_list` and 0518's `verdict_list` included.
2. `a_comparator_without_fork_runs_on_one_thread`: a custom comparator
   with the default `fork` gives the same result with `jobs` 4.
3. **Measured, with the user's go (precise timings):** on seriate-tuto's
   open bench (1,476 snapshots), `settle --phase highs` with `--jobs`
   1, 2 and 4, the time split between fetching and comparing.

## Measured outcome

Filled in at implementation.
