<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0527 — a consumer's Python extensions built on our layers

Status: implemented
Implemented in: 2026-12-04
App: nix
Refs: docs/specs/0526-consumers-built-on-the-quick-workspace.md (mkConsumer, its layers and
        guard; this spec extends it),
      docs/specs/0477-the-extensions-an-rlib-maturin-adds-the-cdylib.md (maturin on a
        compiled workspace: workspace-hack for `-p` builds, the check on what maturin
        compiles),
      a downstream consumer's note of 2026-12-04 (the gap, and two ways to close it),
      Fable's review of 2026-12-04 (mkExtension rather than attribute sets; the overlay
        adds workspace-hack)

## Background

`mkConsumer` (spec 0526) builds a consumer's binaries, tests and clippy on
our compiled quick workspace. A consumer's Python extensions can't use it:
a `cdylib` with a step that writes its `.pyi` stub, and a wheel made by
maturin. Their derivations would need what is internal to
`nix/consumer.nix`: the overlay, the crane arguments our layers share, the
cargo arguments, the guard. Until then, a consumer's extensions compile our
crates again, and 0526's G1 holds for its binaries, tests and clippy only.

## Goals

- **G1.** A consumer's `cdylib`s and maturin wheels build on mkConsumer's
  layers, in quick, with none of our units compiled again, under our guard.
- **G2.** As 0526 G2: nothing in our repository names a consumer.

## Non-goals

- **N1.** Release: as 0526 N1, no reuse guard.
- **N2.** The consumer's packaging steps (its stub generation and
  comparison, its manylinux tag, its install layout): they stay the
  consumer's. We give the building blocks, not a maturin command.

## Specification

- **S1. `mkExtension`**, a function in mkConsumer's result's `passthru`,
  beside 0526's `deps` and `lockCheck`:
  `x.mkExtension { name, steps, installPhase, nativeBuildInputs ? [],
  env ? {} }`. It builds on `x.deps` with our crane, our arguments and the
  overlay; `env` is refused at evaluation on the variables 0526 S3
  reserves. Its build phase runs the guard first (`cargo build` with the
  layers' arguments, 0526 S4), then the consumer's `steps`; the packaging
  is theirs (N2). Inside `steps`:
  - `$CONSUMER_ARTIFACTS` lists the consumer's artifacts from the guard's
    run, one `<kind> <package> <path>` per line;
  - `consumerMaturin`: our maturin, with `maturinArgs` (our profile,
    `--offline --locked`, the target directory, our Python), so that a
    consumer passes no `--release`; `PYO3_ENVIRONMENT_SIGNATURE` (0477) is
    in the environment;
  - `consumerMaturinCheck <log> <crate>…`: fails when maturin's log shows
    a crate compiled other than the named ones, naming it, and when it
    shows nothing compiled at all (a maturin whose output changed would
    make it blind). A crate of ours among the names is refused.
  `mkExtension` takes a consumer built with `build`, whose layers its
  `cargo build` finds fresh; the consumer's directory in the overlay is
  `$CONSUMER_DIR`.
  Each carries its tools by store path and runs in the source root.
- **S2. `cdylib`s with `build`.** mkConsumer's `build` output installs the
  consumer's `cdylib`s in `lib/` (never ours), beside `bin/`.
- **S3. `workspace-hack` in every consumer crate.** The overlay applies
  hakari's own rule to the consumer's crates, members of our workspace
  there: each gets a `[dependencies.workspace-hack]` table with our
  member's path, so a build of one crate alone (maturin's `-p`) resolves
  our crates' features as our build does. `consumerLock` uses the same
  overlay, so the lock agrees. A consumer crate that already names
  `workspace-hack` at one of `gitUrls` keeps its line, patched as any
  crate of ours; a consumer crate of its own named `workspace-hack` is
  refused at evaluation.
- **S4.** In release, the guard and `consumerMaturinCheck` list and
  report; they fail nothing (N1).
- **S5. Locks our rustc can build.** `.cargo/config.toml` sets
  `resolver.incompatible-rust-versions = "fallback"`: a new lock entry
  takes the newest version our rustc builds (the workspace declares no
  `rust-version`, so the toolchain's: nixpkgs' 1.95), not the newest
  published. A `cargo update` gave our lock `kstring` 2.0.5, which needs
  1.96; only a Nix build found it. The file is a Nix source like any
  `.toml` (crane takes them all), so the overlay copies it and
  `consumerLock` resolves the same way. Its cost: one rebuild of our
  layers, nothing compiled differently. Not `rust-version` in our
  manifests: that would promise crates.io users a minimum rustc.

## Alternatives considered

- **A `maturin` command in mkConsumer, with a hook for the stub step**:
  keeps every line of the build ours, but makes us own a consumer's
  packaging (its stub comparison, tags, layout), which differs per
  extension.
- **The blocks as attribute sets** (`x.args // { … }` in the consumer's
  own derivation): `//` replaces anything, our refusal on `env` included;
  the consumer must remember to take our crane and maturin; nothing makes
  it run the guard.
- **The consumer naming `workspace-hack` at a git URL**: a rule to
  remember per crate, which fails the day a second crate is built alone.
- **The consumer reimplementing the overlay and arguments**: what 0526's
  `consumerLock` exists to avoid.

## Test plan

On a fixture consumer `tests/consumer/extension/`: a pyo3 crate with a
`cdylib` and a `post_build` binary writing its stub, and a pyo3 crate built
by maturin, neither naming `workspace-hack`. Locks generated as 0526's
fixtures' (ours plus their entries, `workspace-hack` among them).

1. `consumer-extension-build`: mkConsumer `build`; `lib/` holds the
   consumer's `cdylib` only, `bin/` the `post_build` binary; the guard
   passes.
2. `consumer-extension-wheel`: `mkExtension` running `consumerMaturin`,
   then `consumerMaturinCheck`; 0 units of ours compiled (the overlay added
   `workspace-hack`); the wheel imports in our Python.
3. `consumer-extension-named-hack`: the maturin crate naming
   `workspace-hack` at our URL: also 0.
4. `consumer-maturin-check`: `consumerMaturinCheck` on recorded maturin
   logs (`tests/consumer/maturin/`), no build: a crate of ours compiled; a
   third-party crate outside the names; nothing compiled (blind); a crate
   of ours among the names (refused when the check runs: the names are
   shell arguments of the consumer's steps); a passing log.
5. `consumer-extension-refusals`, at evaluation: `env` setting a reserved
   variable through `mkExtension`; a consumer crate named
   `workspace-hack` (`tests/consumer/collision/`).
6. Release: `consumer-extension-wheel` at release lists and fails
   nothing. By hand at the next `scripts/check --release`, which builds the
   release world anyway; not in `ci`.
7. `consumerLock` run by hand once on the fixture: its lock agrees with
   the generated one, `workspace-hack` included. Not in `ci`: it needs the
   registry, and a committed lock would need remaking at every change of
   ours.

## Measured outcome

2026-12-04, this 12-CPU VM:

- Every consumer test passed. The extension consumer's build compiled
  its two crates only; each wheel's maturin compiled the wheel crate only,
  with `workspace-hack` added by the overlay (test 2) or named by the
  consumer (test 3).
- **A finding, kept as a known case:** a maturin crate without
  `pyo3-stub-gen` compiled `pyo3-build-config`, `pyo3-ffi` and `pyo3`
  again, caught and named by `consumerMaturinCheck`. Our crates all reach
  `numpy` through `pyo3-stub-gen`, and `numpy` turns on
  `pyo3-build-config`'s `resolve-config`; hakari never lists that crate,
  since our members agree on it. A consumer in that case asks for a stub
  line (0526 S5) making hakari carry it.
- Test 7: `consumerLock` on the extension consumer gave our lock's
  packages unchanged, plus the two consumer crates with exactly the
  generated entries' dependencies (`workspace-hack` among them). It
  fetched our repository once, as cargo checks a patched git source.
- `.cargo/config.toml` (S5) rebuilt our quick layers once, as expected.
