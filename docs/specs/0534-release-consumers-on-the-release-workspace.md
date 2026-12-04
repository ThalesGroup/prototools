<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0534 — release consumers on our release workspace: the same shape as quick, no mixed library unit

Status: implemented
Implemented in: 2026-12-04
App: nix
Refs: docs/specs/0526-consumers-built-on-the-quick-workspace.md (N1, which
        this replaces; S1, S3 and S7, extended to release),
      docs/specs/0477-the-extensions-an-rlib-maturin-adds-the-cdylib.md (our
        extensions `rlib`-only, maturin adding the `cdylib`: the form a
        consumer is told to take),
      docs/specs/0532-the-consumer-check-on-cargos-unit-graph.md (the unit
        check, which now compares LTO modes and fails in release too),
      docs/specs/0527-consumer-extensions-on-our-layers.md (`mkExtension`;
        its maturin check, which now fails in release too),
      docs/invariants/0004-no-mixed-library-unit.md (S3, ours)

## Background

0526 N1 left release out: a consumer's release build compiled all our
crates again. The cause, read in cargo's source and measured:

- Under `lto = "thin"` (our release profile), cargo gives every unit an
  LTO mode and hashes it into the unit's identity
  (`compilation_files.rs`). The mode is not in the profile: cargo derives
  it per invocation from the crate types of the targets (`lto.rs`, cargo
  0.96):
  - a unit whose crate types all link (`bin`, `cdylib`, `staticlib`;
    tests too) runs LTO; the libraries under it are **bitcode only**;
  - a library unit mixing `rlib` with `cdylib`, `staticlib` or `dylib`, or
    a `dylib`, needs object code without running LTO, and gives its whole
    dependency closure **object code and bitcode** (a `dylib` alone: object
    only, which merged with bitcode only gives the same);
  - host units (build scripts, proc macros) are object only, always.
- With `lto = false` (quick), every unit is object only, so quick never
  shows this.
- The consumer's library targets: two are `["cdylib", "rlib"]`.
- Ours: none, but one third-party crate is: tree-sitter-highlight declares
  `["lib", "staticlib"]` (for its C API). Its closure (regex, memchr…) was
  object code and bitcode in our workspace build, and bitcode only in
  maturin's build of one extension, which doesn't include protolens: every
  unit of ours above them compiled again in our own release wheels.

Measured (2026-12-04, release, our workspace then an overlay of stand-in
consumer crates with the consumer's real dependency tables, one target
directory, `CARGO_BUILD_JOBS=9`):

| Overlay on our release build | Compiled |
|---|---|
| consumer crates as plain libraries | 16: the consumer's 5 and 11 third-party crates only it uses |
| one crate a `cdylib` alone, one with a binary (clean target directory) | the same 16; none of ours |
| one crate `["cdylib", "rlib"]` and a binary | 307: everything, ours included |
| then a plain library crate added | that crate only |

Reuse in release fails for one reason, a mixed unit, and holds without it
exactly as in quick. Our release build: 401 crates, 439 s.

## Goals

- **G1.** A consumer's release build compiles none of our crates: the
  same shape as quick, on our compiled release workspace, under the same
  checks, failing as in quick.
- **G2.** Every target-side library unit is bitcode only in every
  invocation, ours, maturin's and every consumer's: no mixed unit,
  guaranteed by our invariant and the consumer's check, before any build.
- **G3.** A consumer breaking the rule learns it before anything compiles,
  with the target named and the form that satisfies it.

## Non-goals

- **N1.** Reuse between quick and release: a unit's identity includes the
  whole profile (optimization level, debug info, codegen units, LTO). Two
  sets of layers, one per profile, as today.
- **N2.** Making mixed targets work, e.g. a `cdylib` stub of ours over all
  our crates, to put every invocation in object and bitcode: the mode would
  depend on whether the stub is in the invocation, and maturin's never
  includes it; it would also pay machine code that the LTO link discards.
- **N3.** Rooting our release world at every announcement: `check --nix
  --announce` stays quick. See S4.
- **N4.** A thin `cdylib`-only crate over an `rlib` crate (the other form
  that satisfies S3): accepted by the check, but not the form we tell
  consumers to take (the user's decision, 2026-12-04): one form, ours.

## Specification

- **S1. Release `consumerArtifacts`.** `consumerArtifacts.{build,test,
  clippy}` in release are our release `workspaceArtifacts`, `rustTests`,
  `rustClippy`; `mkConsumer`'s dependency layer starts from them in either
  profile (no more `depsCache`), and `default.nix` exports them in either
  (`consumer-artifacts-release` beside `consumer-artifacts-quick`).
- **S2. One rule for both profiles.** The unit check compares each unit's
  LTO mode beside the rest (`consumer-hakari.py`'s `lto_modes`, a
  transcription of cargo's `lto.rs`, checked against cargo's own source and
  on our real graphs), naming the mixed unit that causes a difference. The
  unit check, the guard and `consumerMaturinCheck` fail in release as in
  quick: the "reported, not failed" branches are gone, and with them the
  guard's `mode` argument.
- **S3. No mixed unit.** A unit is mixed when it is target-side, not a
  test, and its crate types need object code (`bin`, `staticlib`,
  `cdylib`, `dylib`) without all linking (`bin`, `staticlib`, `cdylib`).
  A `staticlib` alone, a `cdylib` alone, or both, are not mixed.
  - **Ours (invariant 0004):** `mixed-check` on our three unit graphs, in
    `ci` in either profile. tree-sitter-highlight 0.26.11 is vendored
    (`vendor/tree-sitter-highlight`, the crates.io package but for
    `crate-type = ["lib"]`), patched in by `[patch.crates-io]` and excluded
    from the members. At its next bump: vendor the new version the same
    way, or drop the patch once upstream makes the `staticlib` optional.
  - **A consumer's own targets:** `mkConsumer` refuses a mixed library or
    example target at evaluation, in either profile, immediately (the
    user's decision): the message names the package, the target and its
    crate types, tells it to make the library `rlib`-only with maturin
    adding the `cdylib` (`mkExtension`, our 0477 form), and warns that
    dropping `rlib` alone leaves the crate unusable from Rust.
  - **A third-party unit the consumer brings:** the unit check refuses a
    mixed unit whose target-side closure meets the closure of our crates'
    units (only those change mode), in either profile, naming the shared
    crates; one whose closure is its own passes.
  - **Profiles:** nothing to add: cargo refuses `lto` in a per-package
    profile ("`lto` may not be specified in a `package` profile").
- **S4. Rooting.** `check --release` roots `consumer-artifacts-release` in
  `.gcroots/release/` after its ci passes (its consumer tests built them).
  Between tagged releases, a consumer's first release build after a bump
  builds our release workspace once, from our derivation, and roots it
  itself (0526 S7's rule).

## Alternatives considered

- **Keep N1** (consumers compile our crates in release): avoidable, and it
  leaves release outside the guard.
- **A `cdylib` in our stub** (`consumer-features`): measured, it moves only
  the stub's own closure (34 crates, `prototext-core` untouched), and only
  in invocations including the stub. N2.
- **tree-sitter-highlight as an exception** (allowed, since it is in both
  our build and the consumer's): true for whole-workspace builds, false
  for maturin's, which recompiled our crates above its closure in our own
  release wheels; and the rule would carry an exception.
- **The rule on crate types only, at evaluation:** misses third-party
  crates; the unit graph shows every unit's crate types and its side,
  which gives the host exemption exactly.
- **`cargo --build-plan`** (each unit's flags, from cargo itself): no
  longer accepted by our cargo.

## Test plan

In `ci-quick` (nothing compiled):

1. `consumer-mixed-refused` — the mixed fixture refused at evaluation; the
   crate-type rule (`isMixed`) on cargo's cases: `["cdylib","rlib"]`,
   `["lib","staticlib"]`, `["dylib"]` mixed; `["staticlib"]`, `["cdylib"]`,
   `["cdylib","staticlib"]`, `["lib"]`, `["proc-macro"]` not.
2. `consumer-lto-shared`, `consumer-lto-disjoint` — hand-written release
   graphs: a third-party mixed unit sharing a crate with ours, refused,
   naming it; one with a closure of its own, passing.
   `consumer-lto-modes` — cargo's modes on the first, as expected.
3. `no-mixed-library-unit` — invariant 0004 on our graphs (also in the
   release ci); `no-mixed-library-unit-fails` — the check failing on a graph
   with a mixed unit.

In the release ci (`check --release`):

4. `consumer-release-fixture-{build,test,clippy}`, `consumer-release-
   extension-build` (a `cdylib` alone), `consumer-release-extension-wheel`
   (form 1, through maturin): on our release workspace, the guard and
   maturin's check passing: none of ours compiled.
5. `consumer-release-agreement-mixed` — the mixed fixture, its checks
   skipped: the guard stops it (the check's verdict is the guard's).
6. The consumer's test 8 in release, at its bump to this revision, after
   its two mixed extensions take form 1.

## Measured outcome

On this machine, 2026-12-04, cargo 0.96 (rust 1.95), x86_64-linux.

- **The transcription of cargo's rule** (`lto_modes`), on our real release
  graph before the vendoring: 10 target-side units object and bitcode,
  exactly tree-sitter-highlight and its closure (aho-corasick, memchr,
  regex, regex-automata, regex-syntax, streaming-iterator, thiserror,
  tree-sitter, tree-sitter-language), the rest bitcode only (317), run
  (11, our binaries), object only (44 target-side build-script runs; 185
  host units). After the vendoring: no mixed unit, 327 bitcode only.
- **maturin's invocations** of our three extensions, before the vendoring:
  each failed the unit check on memchr (bitcode only there, object and
  bitcode in our workspace build). After: all three pass.
- **On the consumer's dependency tables** (stand-in crates, release
  graphs): a `cdylib` alone passes the check; the same crate
  `["cdylib", "rlib"]` is refused, naming it and form 1. A plain library
  crate added after a full rebuild compiled alone: the mode is a property
  of the invocation's shape, stable once reached.
- **Our lock** changed by two lines (tree-sitter-highlight's source and
  checksum); hakari: no change. A consumer remakes its lock with
  `consumerLock` at its bump.
- **Quick:** `scripts/check --nix` passed (ci-quick, with test plan 1–3,
  pypi-quick, crates-io). One fix on the way: tree-sitter-highlight's
  lib.rs `include_str!`s its README.md, which the workspace fileset
  (`.rs`/`.toml` only) left out: the vendored crate is now admitted
  wholesale. And `crates-io`: `cargo package` resolves against the
  vendored registry, which no longer holds tree-sitter-highlight; it is
  patched in there too (`nix/crates-io.nix`), the packages still requiring
  it from crates.io.
- **Not run: the release tests** (test plan 4, 5) and `check --release`
  (the user's decision, 2026-12-04: quick only for now). The release side
  is verified without building only: our release graph, maturin's
  invocations, the measurements above. They run at the next `check
  --release`, a tagged release; until then the first real release build
  of a consumer on our release workspace is the consumer's test 8 (test
  plan 6), where the guard stops any unit of ours compiled again.
- **Not done:** an upstream request to make tree-sitter-highlight's
  `staticlib` optional (outward-facing; not asked).
