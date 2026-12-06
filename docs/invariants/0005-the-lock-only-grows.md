<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0005 — the lock only grows

Spec: docs/specs/0545-the-lock-only-grows.md

## The guarantee

A commit changes `Cargo.lock` only by adding packages, or edges to a
package (a feature turned on). Every package the previous commit locks
from a registry or git keeps its version, source, checksum and
dependency edges. A move is made only as a bump decided under spec 0533,
named in its commit and in the CHANGELOG.

## Why it matters

Consumers pin our lock (spec 0533): their builds use our versions, and a
version that moves under them breaks their bump or, worse, changes what
they build without anyone deciding it. Cargo treats a locked version as a
preference and moves it when a manifest change makes another resolution
attractive, as adding rmcp did (spec 0543).

## Regression tests

- `lock-guard-cases` (`ci`): `scripts/lock-guard.py` on the fixture locks
  in `tests/lock-guard/`: added packages and a gained edge pass; a moved
  edge and a moved version fail, naming the moves; `--allow-moves` passes
  them.
- The preflight (`scripts/check`) runs `scripts/lock-guard` on every
  change to the lock.
