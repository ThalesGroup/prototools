<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0525 — the push decided on the quick world, ci's siblings included

Status: implemented
Implemented in: 2026-12-03
App: scripts/check, default.nix
Refs: docs/specs/0490-two-worlds-and-a-fast-development-loop.md (S2: ci-quick, ci at the quick
        profile; `--nix` and `--release`)

## Background

`scripts/check --release` builds `ci` at the release profile, then `pypi`
and `crates-io`: about 22 minutes of wall time on 2026-12-03 (`ci` alone
1,285 s), most of it compiling and LTO-linking test binaries. Run before
every push, it was not sustainable (the user).

`--nix` built `ci-quick` only: `ci` at the quick profile, the same members,
staged recipes included. It missed `ci`'s siblings in nix.yml, `pypi` and
`crates-io`; `crates-io` is what caught spec 0520's regression, under
`--release` only.

## Goals

- **G1.** A push is decided on `--nix`, which covers everything nix.yml
  builds, at the quick profile.
- **G2.** The release world is checked before a tagged release.

## Non-goals

- **N1.** Making the release check itself faster (test binaries without
  LTO, one test binary per crate): a later spec if wanted.

## Specification

- **S1.** `default.nix`: `pypi-quick`, the wheels at the quick profile,
  built as `ci-quick` is.
- **S2.** `scripts/check --nix`: `ci-quick`, then `pypi-quick`, then
  `crates-io` (`cargo package --no-verify`: no compilation, the same in
  both worlds).
- **S3.** `--release` is for a tagged release. Downstream pins (the
  tutorial, prototools) import ours at the quick profile, whose
  derivations `--nix` leaves in the store.

## Measured outcome

2026-12-03, the first `--nix` run with S2, the workspace already in the
store: `CI-QUICK PASSED` in 156 s; `ci-quick` 52 s, `pypi-quick` 29 s (its
quick wheels built once), `crates-io` 21 s. The siblings add under a minute
to the push; the release check (~22 min) leaves the push path.
