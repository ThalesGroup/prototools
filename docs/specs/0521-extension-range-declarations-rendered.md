<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0521 — extension range declarations, rendered when stored

Status: implemented
Implemented in: 2026-12-03
App: protoback (render)
Refs: docs/specs/0015-proto3-rendering.md (section 19: "not stored; no
        rendering needed", the premise this spec corrects);
      docs/specs/0018-variant-annotation-modules.md (the hardwired
        edition orphans, `verification` among them);
      docs/reproto/proto2-proto3-findings.md (Part VII, the same premise)

## Background

`ExtensionRangeOptions.declaration` and `.verification` are marked
`retention = RETENTION_SOURCE`. 0015 section 19 and findings Part VII
concluded that they never reach a descriptor, so need no rendering.
That holds for what a compiler embeds in a binary. It does not hold for
a descriptor set written with the options retained
(`protoc --retain_options`), and such sets exist in the field: a corpus
read downstream holds 46 snapshots that keep them, among them copies of
`descriptor.proto` with 8 or 12 declarations.

protoback then renders less than the descriptor holds:

- `declaration` is left out: `reserved` (`protoback/src/render/message.rs`)
  passes `&["declaration"]` as the exclusion list of the range's options.
- `verification` is rendered as an orphan (`///` comment): 0018 put it
  with `features` and `feature_support` among the edition orphans every
  variant has (`EDITION_ORPHANS`, `protoback/src/variant.rs`).

Reproduced on 2026-12-03 with protoc 36.2, a proto2 file with three
declarations on `extensions 100 to 199` (one matching an `extend`, one
`repeated`, one `reserved`) and `verification = UNVERIFIED` on
`extensions 300 to 399`. It compiles. With `--retain_options` the set
holds all four options; without, none. protoback renders both sets as the
bare ranges, plus the `verification` as an orphan for the first.

protoback inherited both exclusions when it was ported from reproto
(retired since, spec 0487); they date from reproto's first commit
(`INSIGHTS.md`,
"ExtensionRangeOptions cannot be set in proto2": an "unknown option"
error, and "protoc automatically generates internal options"). Neither
is true of a current protoc: protobuf's own `descriptor.proto` is proto2
and declares its extensions this way, and protoc stores only what the
source sets. The error was likely an older protoc, before extension
declarations existed. Unlike `features`, which proto2 cannot carry, both
options are proto2.

## Goals

- **G1.** A range's `declaration` and `verification`, when the
  descriptor holds them, are rendered as live options, and the rendered
  file compiles back (with `--retain_options`) to the same descriptor.
- **G2.** A descriptor without them renders byte for byte as today.

## Non-goals

- **N1.** The check that tells snapshots that keep source-only options
  from those that strip them (Fable's second request). Its own spec,
  after this one.
- **N2.** `features` and `feature_support`, which protoback leaves out
  of the generic path. `features` needs its own syntax; `feature_support`
  is an ordinary proto2 option, stored at runtime retention, left out by
  association with `features` (spec 0028) and the only difference left
  in `descriptor.proto`'s round trip after this spec. It gets its own
  spec, 0522.
- **N3.** Supporting a protoc that predates extension declarations as
  the compiler of the output. A descriptor that holds the options came
  from a compiler that knew them.

## Specification

- **S1.** `reserved` passes no exclusion for the range's options:
  `declaration` goes through the generic path, which already renders a
  repeated message option as repeated aggregate entries
  (`declaration = { number: …, full_name: "…", type: "…" }`) in the
  composite list. Proto3 output leaves the range out (anomaly B2), its
  options with it; editions output renders both options live, as proto2
  does.
- **S2.** `verification` leaves the hardwired edition orphans
  (`EDITION_ORPHANS` and its test `has_edition_orphans`) and the stock
  variant's `orphans` (`protoback/data/variants/google-protobuf.yaml`);
  another variant may still list it.
- **S3.** Layout: one declaration per entry, as `descriptor.proto`'s own
  source. If the generic path folds a long aggregate otherwise, the
  implementation says so here before adding any rule.
- **S4.** A variant whose `descriptor.proto` lacks the fields: the
  options arrive as unknown fields and are rendered as unknown fields
  are today. Shown by a test, no new code expected.
- **S5.** The record: 0015 section 19, findings Part VII and 0018's table
  say that stored or not depends on how the descriptor was written, and
  that `verification` is not an edition option.

- **S6. Histories.** None is rewritten. A git-seriate history stores
  each descriptor as prototext's annotated text, and the renderer's
  version it records (spec 0464 S1) is prototext's and the schema's:
  protoback's `.proto` text enters neither. A `.proto` tree rendered
  from a history by protoback changes at its next rendering, in exactly
  the files whose descriptors hold the options; keeping or versioning
  such a tree is its front end's.

Audit done for this spec: no other renderer code treats an option apart
for its retention. The other built-in source-only fields
(`FeatureSet.enforce_naming_style`, `default_symbol_visibility`,
`enforce_proto_limits` in protobuf 36.2) live under `features`, an orphan
by N2. Custom options are rendered whatever their retention.

## Alternatives considered

- **Render `declaration` as an orphan, as `verification` today.** Keeps
  the output compilable by a protoc without declarations, but the
  descriptor does not round trip, and no such protoc produced it (N3).
- **Leave `verification` an orphan, render only `declaration`.** The
  explicit `verification = UNVERIFIED` of the reproduction would be lost
  on the round trip, for no compiler that accepts the one and not the
  other.

## Test plan

1. A fixture, text, written by hand (not by protoback): the reproduction
   above, as a set with the options retained and its `.proto`.
   Rendered, compiled with `--retain_options`, the descriptors equal
   (G1). The set without them renders today's text (G2). The range with
   `verification` alone, a case of its own: before, a `///` orphan;
   after, live.
2. protobuf's own `descriptor.proto` (12 declarations at 36.2), built
   with and without `--retain_options`: the round trip of 1 on the
   first; today's output, byte for byte, on the second.
3. A variant without the fields (S4): what is rendered, stated.
4. The suite: unchanged but for `has_edition_orphans` (S2). No embedded
   descriptor in the fixtures carries these options.
5. Orders: git-seriate's sort, `elements` comparator, gives the same
   order before and after on the fixtures; with `text`, the changes are
   stated.
6. Downstream, by prototools, two counts: the rendered files that
   change, and the files whose descriptors carry the options; equal.

## Measured outcome

2026-12-03, protoc 36.2, tests in
`protoback/tests/suite/test_extension_range_declarations.rs`.

1. The reproduction round trips byte for byte; each declaration renders as
   a multi-line aggregate entry, one per declaration, so S3 needed no rule.
   `verification` alone renders live (`test_verification_alone_is_live`).
   The stripped set renders today's text, checked against the binary at
   the previous commit and held by `test_a_stripped_set_renders_bare_ranges`.
2. `descriptor.proto`, kept: its 12 declarations rendered and compiled
   back. The two sets still differ, by `feature_support` alone (N2).
   Stripped: the same output as the previous binary.
3. S4: against a `descriptor.proto` without the field, the declarations
   are unknown fields: `///` orphans `<2> = "…"`, W22, no new code.
4. protoback's tests: 408 passed, none changed but the stock variant's
   (`test_load_returns_the_builtin_defaults`).
5. Orders: the `elements` comparator reads descriptors' wire bytes and the
   history stores prototext's text (S6); neither passes through protoback,
   so no order moves.
6. Downstream counts: asked of prototools.
