<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0546 — consumer-lock: cargo's order, and the edges a consumer's features add

Status: implemented
Implemented in: 2026-12-06
App: nix/consumer-lock.py (consumerLock, jointLock)
Refs: docs/specs/0533-one-resolution-for-us-and-our-consumers.md (S1.3,
        the restore and its `--locked` check, amended here);
        docs/specs/0530-consumers-under-hakari.md (the fragment a
        consumer sends for a feature on a crate we lock)

## Background

prototools' bump to 714691c1 (spec 0543) failed in `consumerLock`: the
restored lock failed its `cargo metadata --locked` check, exit 1, with
nothing of ours gone. Cargo changed two things in it:

1. **Order.** Our lock now holds two `const-oid` (0.9.6 and 0.10.3).
   `write_lock` sorted entries by their version as text, 0.10.3 first;
   cargo orders versions semantically.
2. **An edge gained.** rmcp brought `tracing` into our lock. The consumer
   turns on `valuable` for it, so in its resolution our `tracing-core`
   entry has an edge to `valuable`, which ours lacks. The restore wrote
   our entry verbatim, without it.

The second is the situation spec 0530 handles (a feature of a consumer's
on a crate we lock, sent to us as a fragment), but its fragment is
computed from the consumer's lock, which `consumerLock` refused to write.

## Goals

- **G1.** A restored lock is in cargo's order.
- **G2.** An edge cargo gives one of our entries to a crate it has none to
  in ours is kept, and reported as a feature of the consumer's on a crate
  we lock, pointing at 0530's fragment. The lock is written.

## Non-goals

- **N1.** A version of ours moving: unchanged, a joint determination
  (0533 S3).
- **N2.** An edge of ours to another version: unchanged, refused.

## Specification

- **S1.** Entries are sorted by name, version (semver: numbers as
  numbers, a pre-release before its release) and source.
- **S2.** For each of our entries, a dependency line in cargo's resolution
  naming a crate our entry has no edge to is kept, the lines then sorted
  as cargo writes them. Each is reported: `your features give our NAME
  VERSION -> DEP VERSION: a feature our build lacks`, then how to send the
  fragment (0530 S2). The lock check (0533 S2) compares our edges only, so
  the consumer's build reaches `hakariCheck`, which prints that fragment.
  Once merged, our lock has the edge, and the next `consumerLock` finds it
  ours.

## Test plan

1. `consumer-lock-cases` (ci), two cases added on the fixture registry:
   - order: our fixture workspace holds fixture-h 0.9.0 and 0.10.0; the
     consumer's lock writes 0.9.0 first;
   - feature: the consumer turns on fixture-i's `extra`, an optional edge
     to fixture-j: the lock is written with it, and it is reported.
   Both fail with the tool as it was (the feature case with prototools'
   error, `--locked` refusing the lock).

## Measured outcome

The seven cases pass; with the former tool, the order case fails, and the
feature case exits 1 with the `--locked` error prototools met.
