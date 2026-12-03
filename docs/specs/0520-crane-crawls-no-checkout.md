<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0520 — crane crawls no checkout: the tracked source as a store path

Status: implemented
Implemented in: 2026-12-03
App: nix (default.nix's sources)
Refs: docs/specs/0479-a-local-build-is-the-build-of-its-commit.md (G1:
        a build from a checkout is the build of its commit; `trackedSource`)

## Background

0479 made every Nix source the git-tracked files of the checkout. A
derivation built from a checkout should then be the derivation of its
commit, whatever else lies in the working tree.

It was not. On 2026-12-03, at the same commit, `nix-instantiate -A
git-seriate` gave one `.drv` from the main checkout and another from a
clean clone and from `builtins.fetchGit` (those two agreed). The
difference, followed down the graph, was one more `Cargo.toml` in the
dependencies' dummy source: an ignored bench crate under `stash/`.

The cause is crane, not the filter. `mkDummySrc` (crane at the pinned
revision, `lib/mkDummySrc.nix`) crawls a filtered source's `origSrc`,
the unfiltered checkout, for `Cargo.toml` files, so that it can stub
them; `vendorCargoDeps` does the same for cargo config files. Any
untracked crate in a checkout entered `depsCache`, and from it every
Rust derivation: a local build was not the build of its commit, and a
downstream that pins the commit (seriate-tuto, prototools) could not
reuse a build made from a checkout.

## Goals

- **G1.** A derivation evaluated from a checkout is the one evaluated
  from a clean clone, from `builtins.fetchGit` of the commit, and from
  a copy without `.git`, whatever is untracked or ignored in the
  checkout.
- **G2.** `depsCache` stays independent of the crates' code: editing a
  `.rs` file does not change it (crane's reason for crawling
  `Cargo.toml` files at evaluation).

## Non-goals

- **N1.** Patching crane. The behavior is deliberate there (a filtered
  `src` would hide the files it must stub); a store path avoids it
  without a fork.

## Specification

- **S1.** `nix/tracked.nix`'s `toSource` returns the filtered tree's
  store path (a string), no longer the `lib.fileset` value. A store path
  carries no `origSrc`, so crane crawls the filtered tree itself.
- **S2.** A store path can't be turned back into a file set
  (`lib.fileset.fromSource` refuses a string). `workspaceSrc`'s file set
  is named, `workspaceFileset`, and `cratesIoSrc` and `stagingSrc`
  extend it instead of `fromSource workspaceSrc`. Every other user takes
  the store path as before (`src`).

The change moves every Rust derivation once: the dummy source is now
cut from the store path. A first build after it rebuilds the
dependencies. It also drops from that dummy source the two tracked
Cargo projects `workspaceSrc` subtracts (`demo/bobapp`,
`grehack2026/game`), which the crawl of the checkout had put back.

## Alternatives considered

- **Exclude `stash/` from crane's crawl.** It cures one directory: an
  untracked crate anywhere else leaks the same way.
- **Pass `dummySrc` to `buildDepsOnly` only.** `vendorCargoDeps` crawls
  `origSrc` too, for cargo configs; S1 covers every crane entry point at
  once.

## Test plan

1. G1: `git-seriate`'s `.drv` from the main checkout (an ignored crate
   in `stash/`), from a clean clone, and from a `git archive` copy, all
   with S1: equal.
2. G2: in a clean clone with S1, a comment appended to a `.rs` file:
   `depsCache`'s `.drv` unchanged.
3. `scripts/check --nix` and `--release`.

## Measured outcome

2026-12-03, at de699b56 plus S1:

1. Equal: `nlv4pp49…-git-seriate-0.4.0.drv` from the main checkout
   (with `stash/cyclebench/Cargo.toml`, ignored), a clean clone and a
   `git archive` copy. Without S1 the checkout gave `w49psyi6…`, the
   clean clone and `fetchGit` `54si65vp…`.
2. `depsCache`: `4rc3fnm2…-prototools-deps-deps-0.4.0.drv` before and
   after the edit.
3. `scripts/check --nix` passes (CI-QUICK, 306 s). `--release`
   first failed at `crates-io`: `fromSource` refused the store path,
   hence S2. After S2 it passes (CI PASSED), `git-seriate`'s `.drv`
   unchanged by S2; `nixpkgs-staging-python` and
   `nixpkgs-staging-check`, which take `stagingSrc`, evaluate.
