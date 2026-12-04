<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0532 — the consumer check on cargo's unit graph, per side

Status: implemented
Implemented in: 2026-12-04
App: nix
Refs: docs/specs/0530-consumers-under-hakari.md (S2, S4 amended here; N3 closed),
      docs/specs/0526-consumers-built-on-the-quick-workspace.md (G1; S4, the guard),
      a downstream consumer's note of 2026-12-04 (its build pass stopped by the guard
        at aa358da4, its log), Fable's reviews of 0530 and 0532

## Background

0530's hakari check compared the lines hakari generates over a consumer's
overlay with the features `cargo metadata` resolves for our workspace. That
resolution merges the target and build-host sides, every platform and the
dev-dependencies. 0530 deferred the consequence (N3). On 2026-12-04 it
showed: a consumer's crates turn on `log`'s `std`, which our build compiles
without; `cargo metadata` reported `std` resolved somewhere, so the check
passed, and the fragment dropped the `log` line. The consumer's dependency
layer compiled `log` again, then `prototext` and `fdp-scan`, and the guard
(0526 S4) stopped it. `rand`, which our build has on the host side only,
was dropped from the fragment on the same mistaken basis.

What decides whether a unit of ours compiles again is cargo's own unit:
its package, target, mode, features, profile, side, and the units it
depends on. Cargo prints a build's unit graph without building anything
(`cargo build --unit-graph`, version 1 JSON). Measured on our workspace:
564 units; with an explicit `--target`, target-side units carry the triple
and host-side units none.

## Goals

- **G1.** The consumer check is exact for what cargo resolves: it fails
  when a unit of ours, as cargo's graph describes it, would differ in the
  consumer's build, before any build. What the graph doesn't hold (compiler
  flags, the environment build scripts read, their outputs, the sources,
  the compiler) is held by construction: 0526 S3's refusals, the lock's
  subset check, the fixed vendor path (0530 S8); the guard (0526 S4) stays
  the backstop.
- **G2.** The fragment is per side: a line is kept where the consumer's
  units turn on features the baseline's lack, on the same side.
- **G3.** The check's verdict and the guard's agree on every fixture, as a
  standing test: a disagreement is the next gap, found in our `ci-quick`.

## Non-goals

- **N1.** Replacing hakari as the source of the stub: the fragment stays
  hakari's per-section output (0530 G2), only its filter changes.
- **N2.** As 0530 N2: a crate only the consumer uses, or a locked crate it
  uses where no unit of ours depends on it, compiles again at the
  consumer's cost; no unit of ours.

## Specification

- **S1. The unit graphs.** `cargo <command> --unit-graph -Z
  unstable-options`, offline, with the layer's own arguments and an
  explicit `--target` (the build platform's triple), so that each unit's
  side shows; nothing compiled.
  - `RUSTC_BOOTSTRAP=1` is set on that one command only, never in a
    derivation's environment: build scripts probe it and would compile
    differently. An unstable flag is tolerable here because our toolchain
    is pinned: the format can change only at a pin bump, where the graph's
    `version` other than 1 fails the check, naming it.
  - maturin sets `PYO3_*` variables for cargo, which
    `pyo3-build-config`'s build script reads, outside the graph: a
    mismatch only that environment makes passes this check and is caught
    by `consumerMaturinCheck` after the build (0527 S1).
  - The graph with `--target` models a build run without it; where the
    real build shares a host and a target unit, the model is stricter, not
    laxer (reasoning; G3's test holds it).
  - The graphs: ours, per command (`build`; `test --no-run`; `check` for
    clippy), one derivation each, shared by every consumer; the
    consumer's, on the overlay with mkConsumer's arguments for the command
    (`allTargets` and `features` included); for each maturin build of
    `mkExtension`, the consumer's graph with the arguments maturin passes
    (its package, its features, `--lib`); the baseline's (S3), our
    workspace without the stub, `workspace-hack` generated without it.
- **S2. The check** (replaces 0530 S4's line and metadata comparisons): in
  the consumer's graph, the units of our packages and their whole
  dependency closure.
  - A unit of one of our packages must come from our member (a path source
    in the overlay): one fetched from git because a `[patch]` stopped
    applying has our name and version, and fails, naming its source.
  - Each unit of the closure must equal a unit of our graph for the same
    command, compared as cargo prints it with paths normalized (our
    members' and the vendor directory's prefixes): package and source,
    target, mode, platform, features, the whole profile, every other field
    a later cargo adds; and its dependencies, compared by the keys of the
    units they point to, not by index.
  - The first unit that has no equal fails the check, naming it and our
    unit of the same package, target and side, with the fields that differ.
    Units outside the closure are not compared (N2).
- **S3. The fragment** (amends 0530 S2), per mkConsumer call
  (`passthru.stubFragment`, from that call's graph): hakari's lines over the
  overlay on crates of our lock, kept when, on the side its section stands for
  (`dependencies`: target; `build-dependencies`: host; the build
  platform's `target.'<triple>'` section: that triple), a unit of that
  crate in the consumer's graph has features beyond every unit of the same
  version in the baseline's graph, on that side. Lines only under another
  platform's section are dropped: they help no consumer's build here, and
  add features to our binaries there. A consumer with several calls (build,
  test, clippy) sends each call's fragment; `scripts/consumer-features-merge`
  unions them, so the stub covers the union of its graphs (a feature only
  its clippy pass turns on included).
- **S4. The stub gets an empty build script,** as hakari gives
  `workspace-hack` one: cargo attaches a package's build dependencies to
  its build script, so without it the stub's host-side lines never reach
  the resolution, nor hakari's output.
- **S5. Build inputs: our environment is the authority.** Each build input
  extends `PKG_CONFIG_PATH`, `NIX_CFLAGS_COMPILE` and `NIX_LDFLAGS`, which
  build scripts probing with pkg-config or cc watch (`highs-sys` among
  ours): a unit graph identical, a fingerprint different. `mkConsumer`
  refuses at evaluation any of its `buildInputs` ours lacks, naming them;
  a consumer needing a native library asks us, by note with the user's
  approval, to add it to our own inputs. `nativeBuildInputs` (tools on
  `PATH`) stay allowed.
- **S6.** 0530 N3 is closed; the guard (0526 S4) stays as the backstop.
- **S7.** The consumer of 2026-12-04's fragment is recomputed by S3 at the
  new revision, and our `workspace-hack` regenerated from it.

## Alternatives considered

- **`cargo tree` parsed per side (0530's option a):** a human-oriented
  format, with host-ness to infer from section headers and proc-macro
  marks; the unit graph says it per unit.
- **Comparing every unit of our lock, not the closure of ours:** fails on
  a locked crate the consumer uses where no unit of ours depends on it
  (`rand` on the target side), which changes none of ours.
- **Comparing a key of chosen fields:** misses what the key leaves out (a
  source, an edge, a profile setting, a field a later cargo adds); the
  unit as cargo prints it, paths normalized, leaves out nothing.
- **Staying on stable flags only:** stable cargo has no machine-readable
  per-unit resolution.

## Test plan

1. `consumer-unit-check-log`: a fixture turning on, on the target side, a
   `log` feature our build lacks (`max_level_debug`, no crate pulled in),
   on which crates of ours depend (`fdp-scan`, `git-seriate`): the check
   fails before any build, naming `log` and the feature. The 2026-12-04
   case itself, `std`, our stub carries since S7.
2. `consumer-unit-check-host-only`: a fixture using on the target side a
   locked crate our build has on the host side only (`rand`'s
   `small_rng`), with no unit of ours depending on it there: the check
   passes, and the fixture is built: none of ours compile.
3. **G3, the agreement test:** every fixture's check verdict equals the
   guard's. The passing ones are built and compile none of ours; the
   failing ones are also built once with the check skipped, and the guard
   stops them.
4. A crate of ours from git (a `[patch]` not applying), on a recorded
   unit graph (no network in the sandbox): the check fails, naming the
   source.
5. S4: a host-side fragment line shows in the regenerated
   `workspace-hack`'s `build-dependencies`, and in our unit graph on the
   host side.
6. A maturin build's graph: the extension fixture's wheel crate checked
   with maturin's arguments, passing. A variant lacking `pyo3-stub-gen`
   (0527's known case) passes it too, since no unit of ours is in a pyo3
   wheel's closure (N2), and `consumerMaturinCheck` names
   `pyo3-build-config` compiled again: the consumer's cost, named.
6b. G3 with an extra build input (S5): a fixture whose `buildInputs` add
   one ours lacks is refused at evaluation; built once with the refusal
   bypassed (a test-only argument), the outcome, the guard stopping it or
   not, is recorded in the measured outcome as the refusal's evidence. The
   same for an extra native build input, which stays allowed.
7. The fragment of fixture 1 holds the `log` line in `dependencies`.
8. By hand: the 2026-12-04 consumer's recomputed fragment, adopted, makes
   its check pass; its layers then compile none of ours.

## Measured outcome

2026-12-04, this 12-CPU VM:

- **On the consumer of 2026-12-04, before any Nix work:** its build
  pass's graph against ours named exactly its failure (`log` `+std`, on
  the target side, where our build had no features). Its fragment
  recomputed per side over its three passes (S3) added `log` (`std`, both
  sides) and `rand` (`small_rng`, target), kept `simd-adler32`, and dropped
  `simdutf8`'s three other-platform lines; with it in our stub, its check
  passed. `workspace-hack` gained those three lines (S7).
- **S4:** with the empty build script, the stub's build unit depends on
  its host-side line (`rand_chacha`) in our graph; without it, it didn't.
- **S5, measured with the refusal bypassed:** one extra build input
  (`zlib`) reran `highs-sys`'s build script, and `highs`, `seriation` and
  `git-seriate` compiled again; the guard stopped it. One extra native
  build input (a tool on `PATH`) compiled the consumer's crate only.
- **G3:** the drift, `log` and own-feature fixtures, refused by the
  check, were each stopped by the guard when built with the check skipped;
  every passing fixture built with none of ours compiled.
- A first `log` fixture on `std` passed the check once the stub carried
  `std`: the fixture now turns on `max_level_debug`, which our build lacks.
- Our three unit graphs: 566 units for `build`.
