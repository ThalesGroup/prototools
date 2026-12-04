<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0526 — consumers built on the quick workspace, no unit of ours compiled again

Status: implemented
Implemented in: 2026-12-04
App: nix, scripts/check, prototext
Refs: docs/specs/0491-the-tests-built-on-the-products-compilation.md (reuseGuard, the layers
        and their guard),
      docs/specs/0477-the-extensions-an-rlib-maturin-adds-the-cdylib.md (S7: hakari's
        platforms; features that split recompile),
      docs/specs/0525-the-push-decided-on-the-quick-world.md (S3: downstream pins import
        ours at the quick profile, which `--nix` builds),
      a downstream consumer's proposal and measurements, 2026-12-04

## Background

Downstream projects take our tools at a pinned revision, at the quick
profile: their derivations are ours, store hits, nothing compiled. A
downstream crate that *links* our libraries is another matter: Cargo
compiles a library dependency inside the consumer's build, and reuses a
compiled unit only within one workspace, at the same source path, flags and
resolved features. A consumer measured on 2026-12-03 compiled our crates
three times per build, once per dependency build of its own.

Measured by that consumer (our tree at b3b45807, quick): its crates built
as members of our workspace, on our compiled artifacts, compiled **0** of
our units again, in local Cargo and in crane (6 s against 195 s from
scratch). Two conditions: the features it resolves on crates we lock must
already be on in our build, and its git dependencies on our repository must
be redirected to our members. A feature it turned on through a crate we
don't use (a dependency of a dependency) recompiled 21 to 29 of our units
until our build had it too.

Our announced quick builds are rooted by nothing: a `nix-collect-garbage`
deletes them (453 paths, measured there), and every consumer compiles them
again.

## Goals

- **G1.** In the quick profile, a consumer's crates build with no unit of
  ours compiled again, and a build that would compile one fails, naming it.
- **G2.** Our repository names no consumer, no consumer's host, and holds
  nothing private: what is specific to a consumer is an argument. This
  holds for this spec, the code, the commit messages and the changelog.
- **G3.** The quick build of a revision we announce survives garbage
  collection on this machine.

## Non-goals

- **N1. Release.** Each consumer compiles our crates once per build, with
  our profile; `mkConsumer` builds them in release without a guard, and
  nothing is exported for release (the user's decision, 2026-12-04). Under
  thin LTO, a library's compilation depends on the kinds of final
  artifacts the build around it links. Measured: a consumer derivation
  shaped like ours reused all our units in crane (0 again), while a real
  consumer crate with other final artifacts compiled all 11 of our crates
  again. Reuse in release would hold only for consumers shaped like us,
  and the final link redoes code generation anyway.
- **N2.** Testing a consumer's reuse before our push: without its manifests,
  we can't. G1 is verified for real by the consumer's guard at its next pin
  bump; it pins, so nothing breaks silently. Our `ci-quick` verifies the
  function (Test plan).
- **N3.** Our tools: a consumer's derivations of them already equal ours.

## Specification

- **S1. The exported workspace, quick only.** `default.nix` exports
  `consumerArtifacts.{build,test,clippy}` at the quick profile: crane's
  target directory after `cargo build`, `cargo test --no-run` and
  `cargo clippy` on the workspace, each on the layer below (`depsCache`,
  then `workspaceArtifacts`). Those `ci-quick` already builds are reused.
- **S2. The consumer's lock.** The consumer commits its own `Cargo.lock`,
  made on the overlay (S3) from our lock at the pin.
  - `default.nix` exports `consumerLock { name, src, gitUrls }`, a script
    (`consumer-lock <path>`) that assembles the same
    overlay as `mkConsumer` from the consumer's sources and lets Cargo
    complete our lock. Consumers don't reimplement the overlay. It runs
    outside the sandbox, since Cargo needs the registry to complete a
    lock. It must leave our entries as they are; the subset check below is
    what verifies it.
  - `mkConsumer` builds `--locked`. Before the build, a subset check
    compares parsed entries: every package of our lock is in the
    consumer's, with the same name, version, source and checksum.
    Dependency lines are not compared: Cargo rewrites `name` to
    `name version` when the consumer brings a second version of a crate.
    A failure names the crate that moved.
- **S3. `mkConsumer`**, a function of `default.nix` (`nix/consumer.nix`):
  `mkConsumer { name, src, cargoLock | cargoLockContents, gitUrls,
  command ? "build", nativeBuildInputs ? [], buildInputs ? [], env ? {} }`.
  - `src` is one crate, or a virtual workspace naming its crates (no
    globs). A root manifest with `[workspace.dependencies]` or
    `[workspace.package]` is refused at evaluation: in the overlay, our
    workspace would answer for them.
  - The overlay: our workspace source, `src` under `consumers/<name>/` (its
    virtual root manifest, lock and `.cargo/` left out), its crates added
    to the root manifest's members; our toolchain, environment and `pkgs`
    kept. The consumer's root `[patch]` and `[profile]` don't apply: ours
    do.
  - For each URL in `gitUrls`, a `[patch."<url>"]` maps each of our crates
    the consumer names to its member path.
  - `command` is `build`, `test` or `clippy`; any other is refused.
  - The consumer's own build inputs are added. Any attempt to change a
    variable our build scripts read (`PROTOC`, `PYO3_PYTHON`, the others
    `nix/rust.nix` sets) is refused at evaluation, with a message naming
    it, rather than failing in the guard several units later.
  - Its profile is the import's `cargoProfile`: a consumer asks for
    release by importing ours with `{ cargoProfile = "release"; }`.
  - It builds at `/build/source`, with our layers' arguments (`--locked
    --no-default-features --workspace`, the consumer's crates' default
    features asked for by name), so that Cargo resolves our crates' features
    as our build did. In three layers: `consumerArtifacts.<command>` in
    quick, our `depsCache` in release (N1); then the overlay with the
    consumer's crates as dummies, its dependencies (and in release, our
    crates, compiled there with our profile); then its crates.
  - Its output: with `build`, the consumer's binaries in `bin/`; with
    `test`, its test binaries run, each in its crate's directory (not its
    doctests: `cargo test --doc` would select ours too); with `clippy`,
    `-D warnings`.
- **S4. The guard** (`nix/consumer-guard.sh`, `.jq`). In quick, the last
  two layers run under it, stricter than 0491's `reuseGuard`:
  - "ours" is a package named in our members' manifests, not a path. A `[patch]` that stops applying leaves the crate fetched from git
    under the same name, and still caught.
  - It also fails on any package whose source is one of `gitUrls`, and on
    Cargo's "patch … was not used" warning.
  - When it fails on a unit of ours, it prints the likely cause: the first
    crate of our lock compiled again, with its features there and in the
    layers below (their fingerprints), so the missing stub line (S5) is
    found without a search.
  - In release, only the last two clauses and the blind-guard check
    apply.
- **S5. One stub crate, `consumer-features`**, in our workspace, with no
  code, `publish = false`. Its dependencies are feature lines on crates we
  already use, the union of what consumers resolve on them. hakari folds
  them into `workspace-hack`, so our binaries, and nixpkgs', carry those
  features.
  - A check, from the lock alone: every crate the stub names has in our
    lock a dependent other than the stub and `workspace-hack`. Where we
    hold two versions of a crate, the stub line selects the one we use.
  - A feature line may pull optional dependencies new to our lock (a
    compression backend, for instance). That growth is allowed, and shown
    in the diff the user approves.
  - A line is added at a consumer's request, by note, with the user's
    approval. Each addition gets a changelog line, since it changes our
    released binaries; neither it nor its commit message names the
    consumer.
  - A line no consumer needs any more is removed the same way: a note, the
    user's approval, a changelog line. Until then it stays in our
    binaries.
- **S6. `prototext/build.rs`** prints `rerun-if-changed` paths relative to
  the package root, as Cargo interprets them. Today they are absolute: our
  tree moved to another directory recompiled 9 units (measured).
- **S7. Roots.**
  - `scripts/check --nix --announce`, once every step passed, roots
    `ci-quick`, `pypi-quick` and S1's artifacts (`consumer-artifacts-quick`)
    under `.gcroots/announced/` (gitignored), with the revision in
    `.gcroots/announced/revision`. Each announcement replaces the previous
    roots. A plain `--nix` run roots nothing, so a check of
    unfinished work never unroots what was announced.
  - That root only serves our own loop, at our latest announcement. A
    consumer pinned to another revision keeps its own out-link on
    `consumerArtifacts` at its pin: it is a build input of the consumer's
    derivations, so their result links don't keep it. This is the
    consumer's part of the contract.

## Alternatives considered

- **A lock merged by text** (our entries, then the consumer's absent from
  ours): a union is not a resolution. The consumer's entries name versions
  our lock may not hold, so Cargo would have to resolve again offline
  during the build, and crane needs the final lock at evaluation to vendor.
- **Rooting on every `--nix` run:** a work-in-progress check would unroot
  the announced revision.
- **The consumer compiles our crates in its own workspace**, once per
  profile with its own workspace-hack. That is the floor without this
  spec: one compilation of ours per consumer and per profile, where G1
  asks for none.
- **Prebuilt rlibs across workspaces:** Cargo has no such reuse. A unit's
  fingerprint includes its workspace's resolution and paths.
- **A stub naming each consumer**, or `mkConsumer` holding the consumer's
  URLs: these would put consumers and possibly private hosts in a public
  repository (G2).

## Test plan

All in `ci-quick` (`nix-build -A consumer-tests.<name>`), on consumers
under `tests/consumer/` whose URL for us is our public repository's, and
whose locks are ours with their own entries appended (no copy of our lock
to keep in step).

1. `consumer-guard-clauses`: the guard on recorded Cargo messages
   (`tests/consumer/guard/`), no build: a package of ours from a git
   source; the "patch was not used" warning; a run with no fresh unit (the
   blind guard); a unit of ours compiled again, with its likely cause; and a
   passing run, whose executables are listed. The first two can't be shown
   by a sandboxed build, which has no network.
2. `consumer-fixture-{build,test,clippy}`: the fixture built with each
   command (the test one with a dev-dependency, its test run), the guard
   passing. `consumer-command-refused`: another command refused at
   evaluation.
3. The fixture links `prototext`, `prototext-core`, `prototext-upb` and a
   pyo3 crate (`fdp_scan_lib`), so the environment their build scripts
   read is exercised.
4. `consumer-fixture-feature-drift`: the `drift` consumer turns on
   `serde_json/raw_value`, which our build lacks. Its dependencies' layer
   is expected to fail, naming `workspace-hack` compiled again, `serde_json`
   as the likely cause and `raw_value` among its features
   (`testers.testBuildFailure`).
5. `consumer-lock-subset`: our lock with `serde_json` at another version,
   named by the lock check; our lock against itself, no problem.
6. `consumer-features-check` (both `ci`s): S5's check on the stub.
   `consumer-features-stray`: a stub naming a crate we don't use, refused.
7. `prototext-build-paths` (both `ci`s): prototext's build script output,
   in the workspace's artifacts, holds no absolute path.
8. `--announce` is checked by hand at the first announcement: `.gcroots/announced`
   holds the attributes after the run.

## Measured outcome

2026-12-04, this 12-CPU VM, another repository's builds running alongside
(load about 35):

- `scripts/check --nix`, the workspace already compiled by the dev shell:
  `CI-QUICK PASSED` in 278 s, `ci-quick` 245 s.
- The fixture's layers compiled only the fixture's own crate
  (`consumer-fixture-app`, a dummy in the dependencies' layer, then the
  real one): none of our units and no third-party crate, `tempfile` (the
  dev-dependency, which our tests use) included. The guard passed for each
  command.
- The drift consumer's dependencies' layer stopped at `workspace-hack`,
  after `serde_json` compiled again with `raw_value`; the message names
  both and the stub file.
- One rooted quick world, `consumer-artifacts-quick` (the three target
  directories and the dependency cache below them): 448 MB.
