<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0530 — consumers under hakari: the stub is hakari's output, the overlay checked

Status: implemented
Implemented in: 2026-12-04
App: nix, consumer-features, scripts
Refs: docs/specs/0526-consumers-built-on-the-quick-workspace.md (S5, the stub this spec
        makes hakari's; S4, the guard),
      docs/specs/0527-consumer-extensions-on-our-layers.md (S3: workspace-hack in every
        consumer crate),
      docs/specs/0529-mkconsumer-all-targets-and-features.md (single-crate builds, which
        this makes sound),
      docs/specs/0477-the-extensions-an-rlib-maturin-adds-the-cdylib.md (S7: hakari's
        platforms)

## Background

hakari's guarantee: when `workspace-hack` is what `cargo hakari generate`
makes over a workspace's members, any subset of them built alone resolves
every dependency's features as the whole workspace does. Our layers'
reuse rests on it, and so do a consumer's single-crate builds (maturin,
0529's `allTargets`).

0526 S5 extended it to consumers by hand: a consumer computed feature lines,
we committed them to the `consumer-features` stub, hakari folded them in.
That reimplements, partially, what hakari computes. On 2026-12-04 a
consumer's every layer stopped at our `workspace-hack` (the guard, correctly):
its dependencies turn on `simd-adler32`'s `std`, which its hand-picked lines
left out. `cargo hakari generate --diff` over the overlay (our members and
the consumer's) showed the mismatch before any build; with `workspace-hack`
as hakari generates it there, the consumer's crates built alone resolve as
the overlay does (measured with `cargo tree`). The guard, meanwhile, named a
crate that merely appeared (`cfg-if`) as the likely cause.

## Goals

- **G1.** Whether our `workspace-hack` covers a consumer is decided by
  hakari, over the overlay, before any build.
- **G2.** The stub is hakari's output, filtered; nothing in it is picked
  by hand, and no consumer manifest is read by a script of ours.
- **G3.** As 0526 G2: nothing names a consumer. The stub holds feature
  lines on crates we lock only (the user, 2026-12-03 and 2026-12-04).

## Non-goals

- **N1.** Building on the overlay's generated `workspace-hack`: it would
  differ from the one our layers were compiled with, and every crate of
  ours would compile again. It is computed and compared, never built on.
- **N3. Comparing per side** (target or build host), per platform: a crate
  that is both a normal and a build dependency is two units with separate
  features, and `cargo metadata` merges them. A feature we resolve only on
  one side, turned on by a consumer on the other, passes the check and is
  stopped by the guard at build time. Stable cargo has no machine-readable
  per-side resolution; `cargo tree` per platform and side, parsed, would
  give it (Fable's review, 2026-12-04). Deferred by the user until a real
  consumer meets the case.
- **N2.** Unifying crates only the consumer uses: built alone, one of its
  crates may compile such a crate again. That is the consumer's cost, not
  a unit of ours (its `crates` list for `consumerMaturinCheck`, 0527).

## Specification

- **S1. The overlay's hakari output.** A derivation of mkConsumer,
  `hakariOverlay`, runs `cargo hakari generate` on the overlay, offline on
  the consumer's vendored lock, and keeps the generated `workspace-hack`
  manifest and the overlay's `cargo metadata`. Never built on (N1).
- **S2. The fragment.** `passthru.stubFragment`: the generated lines on
  crates of our lock that turn on a feature our **baseline** never
  resolves, each in the section hakari put it, with hakari's version,
  features and `default-features`. The baseline: our members alone,
  `workspace-hack` generated without the stub, as `cargo metadata`
  resolves them; so a consumer's fragment doesn't change once adopted. A
  consumer sends it to us by note; we commit it as
  `consumer-features/fragments/<hash>.toml`, an opaque hash of nothing the
  consumer names, the user approving.
- **S3. The stub, merged.** `scripts/consumer-features-merge` writes
  `consumer-features/Cargo.toml`'s dependency tables from the fragments:
  per crate and section, the union of features, `default-features` kept
  only if every fragment keeps it off. Then `cargo hakari generate` and
  `manage-deps`, as for any change. A consumer leaving: its fragment
  removed, the stub merged again. A `consumer-features-merged` check fails
  when the stub is not the fragments' merge.
- **S4. The hakari check.** `passthru.hakariCheck`, which every layer
  depends on, so that no build runs on an uncovered consumer:
  - every line hakari generates over the overlay on a crate of our lock
    turns on only features our build resolves (`cargo metadata` of our
    workspace, the stub included): a line turning on another fails,
    printing the fragment to send us (S2). Not "lines equal": a line can
    come from a consumer crate with *fewer* features, which a stub cannot
    reproduce and which changes no unit of ours. A crate of ours in a
    consumer's build alone brings its own requests, which our members all
    resolve alike (or `workspace-hack` forces them, the overlay adding it
    to the consumer's crates), so only a feature we never turn on changes
    one of our units;
  - our packages' features, as `cargo metadata` resolves them in the
    overlay with mkConsumer's feature arguments, equal those of our
    workspace alone: a feature of ours that our build never has fails,
    naming the crate and the feature. No stub line fixes that: it is ours
    to decide whether our build turns it on.
  - Not `manage-deps --dry-run`: the overlay already makes every consumer
    crate depend on `workspace-hack` (0527 S3), and it would refuse the
    accepted case of a consumer naming it at one of its URLs for us
    (patched to our member). Not `verify`: it cannot pass on the overlay
    without lines for crates only the consumer uses (N2).
  In release (0526 N1), it reports and fails nothing.
- **S5. The stub check** (0526 S5) stays: every crate a fragment names is
  in our lock with another dependent; it now reads every section.
- **S6. The guard** (0526 S4) stays, as the backstop for what hakari does
  not model. It no longer guesses a likely cause: on a unit of ours
  compiled again it names it, and points at `hakariCheck`.
- **S7.** The 14 hand-picked lines of acaab860 are replaced by the first
  consumer's fragment, computed by S2 on its overlay at our pin.
- **S8. One vendor path, whatever the lock.** Cargo's fingerprints record
  each vendored crate's source path, and crane's vendor directory is a
  store path depending on the whole lock: a consumer with one crate more
  than ours got another, and every third-party crate, then ours, compiled
  again (`PathToSourceChanged`; the split fixture, 2026-12-04). Every crane
  derivation of ours, and so of a consumer's, reads the vendored sources
  through `$NIX_BUILD_TOP/cargo-vendor`, a link to the lock's vendor
  directory (`cargoVendorStableHook`, nix/rust.nix): the recorded paths are
  the same for any lock. A one-off rebuild of our layers.

## Measured before implementing

On the 2026-12-04 consumer's overlay: of the lines hakari generates on
crates of our lock, one turns on a feature our build never has
(`simd-adler32`'s `std`, the one that stopped its layers); the others
(`once_cell`, a build-side `itertools`) only force features we resolve.
With `simd-adler32` in the stub, our regenerated `workspace-hack` covers
it; the `once_cell` and `itertools` lines are not reproduced, and need
not be.

## Alternatives considered

- **"Lines equal" as the check:** demands lines our hakari cannot
  reproduce (a consumer crate with fewer features than ours), which change
  no unit of ours; measured above.
- **Hand-picked lines (0526 S5 as written):** partial by construction;
  an omission (`simd-adler32`'s `std`) stopped every layer on 2026-12-04.
- **The stub as a mirror of the consumer's manifests:** our public
  repository would hold the consumer's whole third-party dependency list
  and its history; our lock, nixpkgs' vendoring and our builds would gain
  every crate it uses; and the stub check could not hold, since crates we
  don't use are how a feature of a locked crate gets turned on. hakari's
  filtered output is smaller and computed.
- **One merged table, no fragments:** no record of whose lines are whose;
  a consumer leaving means every consumer computing its fragment again.
  Fragments reveal how many consumers there are, nothing else.
- **The guard naming the line to add:** a guess from the first crate
  compiled; it named the wrong crate (`cfg-if`).
- **Resolving only the whole workspace, never `-p`:** maturin builds one
  crate by nature, and the 2026-12-04 mismatch stopped `--workspace`
  layers too: the fault is coverage, which hakari decides.

## Test plan

1. `consumer-hakari-check-drift`: the `drift` fixture (`serde_json`'s
   `raw_value`) fails `hakariCheck`, naming `serde_json`, no build run.
2. `consumer-hakari-check-own-feature`: a fixture turning on
   `prototools-affinity`'s `sysfs-override`, off in our build, fails
   `hakariCheck`, naming the crate and the feature.
3. `consumer-split-features`: two consumer crates turning on different
   features of a crate only they use, not in our lock: `hakariCheck`
   passes, the layers compile none of ours (S8: its vendor directory
   differs from ours).
4. The fixtures' layers pass `hakariCheck` (made hakari-clean: the
   extension's cdylib crate has `pyo3-stub-gen`, as real extensions do)
   and the guard.
5. `consumer-features-merge`: two fragments sharing a crate merge to the
   union; `consumer-features-merged` passes on the committed stub.
6. By hand: the 2026-12-04 consumer's fragment, committed (S7), gives
   `hakariCheck` passing on its overlay.

## Measured outcome

2026-12-04, this 12-CPU VM:

- The first consumer's fragment (S2, S7), computed on its overlay against
  the baseline: the 14 hand-picked lines' crates whose features the
  baseline lacks, plus `simd-adler32` (`std`), a build-side `rand_chacha`
  and `simdutf8` per platform; the baseline already covers `log`,
  `once_cell` and `rand`, which left the stub. Our `workspace-hack` then
  changed by four lines (`simd-adler32` in; `log` and `rand`, which only
  the stub had required, out). With it, S4's check passes on that
  consumer's overlay.
- Every consumer test passed. The drift and own-feature fixtures failed
  `hakariCheck` before any build, naming the crate and the feature. The
  split fixture, whose lock has a crate we don't, compiled `arrayvec` and
  its own crates only, once S8 was in: before it, every third-party crate
  and ours compiled again (`PathToSourceChanged`).
- `manage-deps --dry-run` was dropped from S4 at implementation: it refused
  the accepted case of a consumer naming `workspace-hack` at its URL.
- `scripts/check --nix`: CI-QUICK PASSED in 81 s, after the one-off
  rebuild S8 required.
