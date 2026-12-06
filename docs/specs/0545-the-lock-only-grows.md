<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0545 — the lock only grows: a guard against packages moved by cargo

Status: implemented
Implemented in: 2026-12-06
App: scripts (check, lock-guard)
Refs: docs/specs/0533-one-resolution-for-us-and-our-consumers.md (a consumer's lock
        against ours, and the joint determination of bumps, which a move
        allowed here goes through); docs/invariants/0005-the-lock-only-grows.md

## Background

Consumers pin our lock: their builds use our versions, and a bump is
decided with them (0533). Cargo doesn't keep that promise for us. A
`Cargo.lock` records a resolution, not constraints: on any manifest
change cargo resolves again, and a locked version is only a preference.
Adding one dependency (rmcp, spec 0543) moved three packages we already
locked:

- bindgen's `itertools` edge from 0.10.5 to 0.11.0, which bindgen's
  requirement allows and a new crate had brought in;
- `futures-util` and its siblings from 0.3.32 to 0.3.34, because cargo
  picked the newest `futures` for the new requirement, and it requires
  its siblings at 0.3.34;
- with it, `js-sys`'s edge to `futures-util`.

Nothing of ours flags a move: 0533's `consumer-lock-edge-moved` failed
only because its fixture rewrites bindgen's edge, and the futures move
passed every check. It would have reached consumers, and failed in their
bump.

## Goals

- **G1.** A change to `Cargo.lock` adds packages, or gives a locked
  package an edge (a feature turned on), and nothing else: every package
  the last commit locks from a registry or git keeps its version, source,
  checksum and edges.
- **G2.** A move fails the preflight, in seconds, before anything is
  built, and names each package moved.
- **G3.** An intended move (a bump decided under 0533, a security fix)
  passes on request, listed the same way.

## Non-goals

- **N1.** Workspace members: their dependencies are ours to change, and a
  member's edges move with every manifest edit. They have no source in
  the lock and are not compared.
- **N2.** GitHub's CI (nix.yml): a Nix build has no git history to take
  the base lock from. The guard runs where commits are made.
- **N3.** Telling cargo not to move: it has no such mode (`--locked`
  refuses additions too). Exact requirements (`=x.y.z`) for every locked
  package would make cargo refuse, but they are hundreds of pins to keep
  by hand, and they would constrain consumers' resolution through
  `workspace-hack`.

## Specification

- **S1. `scripts/lock-guard.py BASE NEW [--allow-moves]`** compares two
  lock files. For each package of BASE with a `source`:
  - gone from NEW, or another `source` or `checksum`: moved;
  - an edge of BASE missing from NEW (a dependency named at another
    version, or dropped): moved;
  - an edge to a crate it had none to: gained, listed, not a move.
  Packages only in NEW are counted. Exit 1 when something moved, unless
  `--allow-moves`; the moves are listed either way, with how to pin one
  back (`cargo update -p NAME@NEW --precise OLD`).
- **S2. `scripts/lock-guard [--allow-moves]`** runs it with the last
  commit's lock as BASE (`git show HEAD:Cargo.lock`) and the working
  tree's as NEW; it passes at once when the two are the same.
- **S3. The preflight** (`scripts/check`, every mode) runs it after
  `cargo fmt`. `scripts/check --allow-lock-moves` passes `--allow-moves`.
- **S4. An allowed move** is named in the commit that makes it and in the
  CHANGELOG's "Changed, needing action". The flag is not recorded; the
  commit is the record.

## Alternatives considered

- **A committed list of allowed moves:** recorded by construction, but
  one more file to write and clear for every bump, which are rare and
  already go through 0533's notes.
- **Comparing with the last announced revision** (`.gcroots/announced`):
  catches a move committed and not yet announced, but the announced lock
  is not always on disk, and a commit is where a move is made and
  undone.

## Test plan

1. `lock-guard-cases` (ci): the script on fixture locks
   (`tests/lock-guard/`): additions and a gained edge pass; a version
   moved, an edge moved and a package gone each fail, named; the same
   pass with `--allow-moves`.
2. By hand, at implementation: 0543's lock against its parent passes;
   with bindgen's edge and `futures-util` moved back as cargo had them,
   it fails naming the three moves.

## Measured outcome

0543's lock against its parent: nothing moved, 33 packages added,
`futures-util` gaining four edges (its default features, which rmcp
uses). The lock as cargo first wrote it: three moves named, exit 1. The
guard takes well under a second.
