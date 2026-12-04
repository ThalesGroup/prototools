<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0529 — mkConsumer: clippy on all targets, and features beyond the defaults

Status: implemented
Implemented in: 2026-12-04
App: nix
Refs: docs/specs/0526-consumers-built-on-the-quick-workspace.md (mkConsumer, its arguments
        and guard),
      docs/specs/0527-consumer-extensions-on-our-layers.md (S3: workspace-hack in every
        consumer crate, which makes a build of the consumer's crates alone safe),
      a downstream consumer's note of 2026-12-04 (the two options its migration lacks)

## Background

A consumer migrating to mkConsumer lints with `cargo clippy --all-targets`
(tests, benches and examples, or they rot unlinted), and builds two
development binaries behind features of one crate, so that they are linted
too. mkConsumer's `clippy` lints the workspace's library and binary targets
only, and asks for each consumer crate's `default` features, no others.

## Goals

- **G1.** A consumer lints all its targets, with the features it names,
  on our layers, none of our units compiled again.

## Non-goals

- **N1.** Linting our own tests and benches (`--all-targets` in our
  `rustClippy`): a separate change, with its own lint fixes.

## Specification

- **S1. `features ? []`**: `"<crate>/<feature>"` entries, added to the
  `--features` mkConsumer passes, for any command. A crate of ours, or an
  entry without a crate, is refused at evaluation: one of our crates with
  another feature compiles again. A feature that changes a shared crate's
  resolution is named by the guard, and fixed by a stub line (0526 S5).
- **S2. `allTargets ? false`**, with `command = "clippy"` only (refused
  otherwise): clippy runs on the consumer's crates alone, `-p` each, with
  `--all-targets`, instead of `--workspace`. Their `workspace-hack` (0527
  S3) has Cargo resolve our crates' features as our build does, so our
  units stay fresh, and our own tests are not linted here (N1).
- **S3.** mkConsumer's `clippy` output lists what was linted: the
  consumer's files, one `<crate types> <package> <path>` per line.

## Alternatives considered

- **Our `rustClippy` on all targets**, so that a consumer's
  `--workspace --all-targets` finds our test units fresh: lints our tests
  and benches for the first time (a round of fixes), and rebuilds our
  layers, for a consumer's need that `-p` meets.

## Test plan

1. `consumer-fixture-clippy-all`: the fixture with `allTargets = true` and
   `features = [ "consumer-fixture-app/extra-bin" ]`: its feature-gated
   binary and its test target are linted, the guard passes.
2. `consumer-option-refusals`: a feature of ours, and `allTargets` with
   `build`, refused at evaluation.

## Measured outcome

2026-12-04: `consumer-fixture-clippy-all` linted the fixture's library
(and its test build), both binaries, the feature-gated one included, and
its `links` test; the only crate checked was the fixture's own, none of
ours, not its dev-dependency either. The refusals held. Our layers were
not rebuilt: only the fixture's consumer derivations.
