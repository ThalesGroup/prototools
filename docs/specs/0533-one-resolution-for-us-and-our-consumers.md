<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0533 — one resolution for us and our consumers: our lock pinned, bumps only by joint determination

Status: implemented
Implemented in: 2026-12-04
App: nix
Refs: docs/specs/0526-consumers-built-on-the-quick-workspace.md (S2: the consumer's lock,
        consumerLock, the lock check; amended here),
      docs/specs/0532-the-consumer-check-on-cargos-unit-graph.md (S2: the check, whose
        message this sharpens),
      a downstream consumer's note of 2026-12-04 (its test 8 at b93719d1)

## Background

A consumer's lock is made by `consumerLock`: cargo resolves the overlay
(our workspace and the consumer's crates) starting from our lock. Our lock
came first, the consumer's dependencies after; resolving them, cargo
re-decides some of our versions and edges silently, inside the consumer's
build. At b93719d1 that moved `bindgen 0.72.1 → itertools` from 0.10.5 to
0.11.0 in the consumer's lock. 0532's check stopped the build before
anything compiled, but 0526's lock check had passed: it compares our
packages' versions, not their edges.

Measured on an overlay of the consumer's crates (2026-12-04):

- unpinned, cargo also moved `log` 0.4.33 to 0.4.35 and `bumpalo` 3.20.2 to
  3.20.4, because it chose `zopfli` 0.8.4, which requires `log ^0.4.34`;
- with every package of our lock required at its exact version, cargo
  resolves the same crates by choosing `zopfli` 0.8.3, and none of ours
  moves: the bumps were cargo's preference, not a necessity;
- the edge (`bindgen`'s) is not fixed by version pins; put back verbatim,
  the lock passes `cargo metadata --locked`;
- a joint lock (everything resolved unpinned) pruned to our workspace alone
  keeps every version and edge of ours, and drops only the consumer's own
  crates (584 packages, 556 kept, 28 dropped, no edge changed).

The user's direction: one coherent set of dependencies, decided once and
in one place; a consumer's new dependency that would bump one of ours is
flagged immediately and settled by a joint determination with us; a bump
cargo makes on a whim is refused.

## Goals

- **G1.** A consumer's lock is ours, verbatim, plus its own additions.
- **G2.** A dependency of the consumer's that would move one of our
  versions is refused when its lock is made, naming why; a move cargo
  could avoid is avoided.
- **G3.** A necessary move is decided once, jointly, over the whole set,
  and adopted by us before the consumer uses it.

## Non-goals

- **N1.** Our lock holding the consumer's own crates: its additions stay
  in its lock (our part names none of them).

## Specification

The resolutions are run by `nix/consumer-lock.py`, driving cargo; the
scripts `consumerLock` and `jointLock` (default.nix) run it on the overlay,
outside the sandbox (cargo needs the registry).

- **S1. consumerLock: the consumer's lock is ours plus its additions.**
  1. **Unpinned**, from our lock: cargo's own choice. If it fails, the
     conflict is among the consumer's own dependencies (or the network):
     reported as such, not as ours.
  2. **Pinned**: a temporary crate requires every registry package of our
     lock at exactly its version (renamed dependencies, so that two
     versions of one crate are both pinned; `default-features = false`, so
     that no feature is added; a yanked version still resolves, the lock
     holding it). Our lock has no package from any other source; the tool
     fails if one appears. If the pinned resolution fails while the
     unpinned one succeeded, the consumer's dependencies need one of ours
     to move: `consumerLock` fails at once, translating cargo's reason
     ("our lock holds X at this version", not the temporary crate), and
     asks the consumer to reach out to us for a joint determination (S3).
  3. The pin crate removed, cargo settles the lock (the versions stay, the
     lock preferring them); **our packages' entries are restored in the
     joint lock's form**: their dependency lines resolved to (name, version,
     source) in our lock and written as this lock writes them, `name
     version` where it holds several versions of a crate, the source too
     where two sources hold the same name and version. Then `cargo metadata
     --locked`.
  4. **Additions held back are reported:** each of the consumer's crates
     whose version differs between the unpinned and the pinned resolution,
     with both versions. The consumer accepts, or asks for a joint
     determination: an older release can carry a flaw, and the gap grows as
     our lock ages.
- **S2. The lock check** (amends 0526 S2): our packages' versions, sources,
  checksums, and their dependencies normalized to (name, resolved version,
  source), equal in both locks; the lock format `version` equal; a
  `[[patch.unused]]` table in the consumer's lock refused (a patch that did
  not apply). A lock that moved ours, however made, is refused in every
  build. It complements 0532's unit check, which holds features and sides;
  both stay.
- **S3. The joint determination,** `jointLock { name, src, gitUrls }`:
  1. From the pinned resolution, while cargo refuses it, unpin the package
     of ours that cargo's message names. The message is not an interface:
     if no pinned package can be found in it, the loop stops and says so.
  2. **Pin-back pass:** each unpinned package is pinned again, one at a
     time, and stays pinned where the resolution still succeeds. The
     result: a set of moves from which no single package can be put back.
  3. It writes the consumer's lock (the joint resolution, our unmoved
     entries restored as in S1), our part (that lock pruned to our
     workspace, by cargo, our members alone), and the moved set
     (package, from, to). Our part is checked to name no crate of the
     consumer's.
  4. We adopt our part with the user's approval: `cargo metadata --locked`
     in our workspace, `cargo hakari generate`, the stub's check, `check
     --nix`, an announcement. The commit, the changelog and the
     announcement say which versions moved, never for whom (0526 G2).
  With one consumer, "decided once over the whole set" holds; with
  several, a move adopted for one can make another's pinned resolution
  fail at the new revision, and is settled the same way.
- **S4. The unit check's message** (amends 0532 S2): when a unit differs
  only by its dependencies, it names each that differs, with the version
  here and in ours.

## Alternatives considered

- **Restoring our entries alone (this spec's first draft):** fixes the
  edges, but not a version cargo replaced, and can't tell a whim from a
  necessity.
- **The consumer's dependencies declared in our workspace, our lock the
  only lock:** most reuse and simplest, but publishes the consumer's whole
  third-party dependency set and grows our lock and builds; the user chose
  the joint resolution, which keeps that disclosure out.
- **A joint resolution unpinned:** cargo's preference moves ours for no
  need (`log` here, measured); unpinning only what a conflict names moves
  the least.
- **Asking the consumer to pin its own crates back:** what S1 does
  automatically, with cargo's resolver.

## Test plan

In the sandbox, on a **fixture registry**: a few fixture crates in
`tests/consumer/registry/` (a `Cargo.toml` and an empty library each, two
versions of some), served to cargo by source replacement, offline. A small
fixture workspace plays our part; its lock is made on the registry's older
versions, as a real lock outlives newer releases.

1. `consumer-lock-whim`: the consumer's dependency's newest version needs a
   newer one of ours, its older doesn't: the lock keeps ours, and the
   held-back addition is reported with both versions.
2. `consumer-lock-necessary`: every version of the dependency needs a
   newer one of ours: `consumerLock` fails naming ours and asking for a
   joint determination; `jointLock` moves that one package only.
3. `consumer-lock-own-conflict`: a conflict among the consumer's own
   dependencies: the failure doesn't say "reach out to us".
4. `consumer-lock-second-version`: the consumer adds a second version of a
   crate ours holds once: our restored entries name the version, and the
   lock passes `--locked`.
5. `consumer-lock-pin-back`: given two of ours unpinned where one
   suffices, the pin-back pass pins the other again.
6. `consumer-lock-edge-moved`: our real lock with `bindgen`'s edge moved:
   the lock check names it; a `[[patch.unused]]` table, and another format
   version, are refused.
7. `consumer-units-dependency-message`: the unit check names a moved
   dependency, with both versions.
8. By hand: the consumer of 2026-12-04's lock remade by `consumerLock`
   passes S2; its test 8 then runs.

## Measured outcome

2026-12-04:

- **On an overlay of the 2026-12-04 consumer's crates** (before
  implementing): pinned, cargo chose `zopfli` 0.8.3 and kept our `log`
  0.4.33 and `bumpalo` 3.20.2, which unpinned it had moved for no need; the
  chain (pin, unpin, restore `bindgen`'s edge, `--locked`) gave a lock our
  check accepts. A joint lock pruned to our workspace kept every version and
  edge of ours (584 packages, 556 kept, 28 dropped).
- **On the consumer's lock of test 8,** the lock check reports one problem,
  `bindgen 0.72.1 -> itertools: 0.11.0 in the consumer's lock, 0.10.5 in
  ours`, where 0526's check reported none.
- **The fixture registry's five cases** pass in the sandbox, offline: the
  whim refused with `fixture-b` reported held back; the necessary move
  failing with cargo naming `fixture-a`, and `jointLock` moving exactly
  `fixture-a 1.0.0 -> 1.1.0`; the consumer's own conflict reported as
  theirs; a second version of a crate ours holds once written `name
  version` in our restored entry; `fixture-f` pinned back.
- `cargo update --precise` does nothing on a directory source (measured):
  the fixture workspace's lock is made on a registry of older versions.
- **On the consumer's current dependencies** (its five crates' tables,
  sent by note; stand-in crates with those tables, resolved online):
  `consumerLock` succeeds, nothing of ours moves, nothing of the consumer's
  is held back (`zopfli` 0.8.3 beside our `log` 0.4.33), and the lock check
  finds no problem: its bump is a plain `consumerLock`, no joint
  determination. An older copy of its crates had suggested otherwise
  (`log`, `bumpalo`); measured on the current ones, they don't move.
- The consumer's own `consumerLock` and test 8 at the new revision: to come.
