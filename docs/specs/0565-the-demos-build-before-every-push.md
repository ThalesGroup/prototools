<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0565 — The demos build before every push

Status: implemented
Implemented in: 2026-12-15
App: scripts/check, default.nix
Refs: docs/specs/0525-the-push-decided-on-the-quick-world.md (what
        `scripts/check --nix` builds before a push),
        docs/specs/0394-each-demo-brings-its-own-shell.md (the demo
        shells), docs/specs/0526-consumers-built-on-the-quick-workspace.md (the workspace-hack
        change that broke them unseen)

## Background

The grehack2026 and grpconf2026 demos each run in a Nix shell of their
own, built from the committed sources: the tools, the decks, and two
crates with Cargo locks of their own (`grehack2026/game`,
`demo/bobapp`). Neither shell is a member of `ci`, so no check built
them. When `workspace-hack` gained dependencies on 2026-12-04, the two
locks fell behind; the demos didn't build for eleven days, until a
rehearsal found it (fixed in `632d987c`).

## Goals

- **G1.** A push is not decided while a demo shell doesn't build.

## Non-goals

- **N1. The demos in GitHub's CI.** Their shells carry Neovim, chafa,
  fonts, the game and bobapp: heavy for every runner, for every push.
  The local check before a push is enough to catch a break the day it
  happens.
- **N2. Running the demos.** Building their shells proves the locks, the
  decks and the tools fit; running a deck stays a rehearsal.

## Specification

- **S1.** `demo-shells` builds both shells (`grehack2026-shell`,
  `grpconf2026-shell`) as one target; `demo-shells-quick` builds it in
  the quick world, on the tools `ci-quick` builds, as `pypi-quick` does.
- **S2.** `scripts/check --nix` builds `demo-shells-quick` after
  `crates-io`, within its build limits; a failure fails the check, and
  so stops the push.
- **S3.** It isn't one of `nix.yml`'s steps, so `--list-steps` and the
  ci-workflow check are unchanged.

## Test plan

1. `scripts/check --nix` passes with the step, its log naming
   `nix-build -A demo-shells-quick`.
2. Before `632d987c`, the same step fails on the game's lock (the failure
   this spec is for; seen by hand, 2026-12-15).

## Measured outcome

- `scripts/check --nix` passes with the step, on `be600400`:
  `nix-build -A demo-shells-quick` built both shells in 12 s, the check
  51 s in all (the tools already built by `ci-quick`).
- Before `632d987c`, building the grehack2026 shell failed on the game's
  lock (`no matching package named criterion`), as Test plan 2 says.
