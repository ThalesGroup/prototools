<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0522 — `feature_support`, rendered

Status: implemented
Implemented in: 2026-12-03
App: protoback (render)
Refs: docs/specs/0521-extension-range-declarations-rendered.md (N2: left
        to this spec; the same correction for `verification`);
      docs/specs/0028-editions-features-blocks.md (finding 1: the
        generic path's suppression of `features` and `feature_support`);
      docs/specs/0018-variant-annotation-modules.md (the hardwired
        edition orphans);
      docs/specs/0438-warning-codes-and-fail-on.md (N3: "dropped by
        design");
      docs/specs/0439-option-names-and-feature-paths.md (googleapis: the
        9 options messages that do not round trip)

## Background

`FieldOptions.feature_support` (field 22) and
`EnumValueOptions.feature_support` (field 4) say in which editions a
feature field, or a feature's enum value, exists: `edition_introduced`,
`edition_deprecated`, `deprecation_warning`, `edition_removed`,
`removal_error`. They are ordinary options: runtime retention (stored in
binaries' descriptors too), a message value written as an aggregate,
valid in proto2 (`descriptor.proto` is proto2 and sets it 11 times at
protobuf 36.2).

protoback leaves it out with no trace: `builtin_name`
(`protoback/src/render/options.rs`) returns `None` for it, as for
`features`, and it is among the edition orphans every variant has
(`EDITION_ORPHANS`, `protoback/src/variant.rs`; the stock variant's
`orphans`). The record argues this for `features` only, whose source
form (`features.x = V`) the generic path cannot write (0028, finding 2);
`feature_support` came along by association. It is the only difference
left in `descriptor.proto`'s round trip after 0521, and the 9 options
messages of googleapis' 99,718 that do not round trip (0439).

What is lost is a check, not decoration. Measured with protoc 36.2 on
2026-12-03, a custom feature set (`extend google.protobuf.FeatureSet`)
used from an edition 2023 file:

- with `feature_support = { edition_introduced: EDITION_2024 }` on the
  feature field, protoc refuses the use: "wasn't introduced until edition
  2024 and can't be used in edition 2023";
- without it, protoc accepts. So a rendered feature-set file accepts
  uses its original refused.

The converse does not hold: protoc accepts a feature field without
`feature_support` (the same feature set, with and without it, both
compile). Dropping it never makes a file fail; it makes it permissive.

## Goals

- **G1.** `feature_support`, when an options message holds it, is
  rendered live in proto2 and editions output, and in proto3 output where
  the element is rendered: the file compiles back to the same options.
- **G2.** Where the variant's `descriptor.proto` lacks the field, it is
  visible, never silent: an orphan.
- **G3.** A descriptor without it renders byte for byte as today.

## Non-goals

- **N1.** `features`. It keeps its own rendering (0028), and stays out of
  the generic path.
- **N2.** `map_entry` and the other options implied by the syntax.

## Specification

- **S1.** `builtin_name` returns `None` for `features` alone;
  `feature_support` goes through the generic path, which already writes
  a message value as an aggregate.
- **S2.** `feature_support` leaves `EDITION_ORPHANS` (every kind) and the
  stock variant's `orphans`; another variant may still list it. The
  hardwired list keeps `features`, renamed in comments from "edition
  orphans" only if the name then misleads.
- **S3.** A variant whose `descriptor.proto` lacks the field: the option
  arrives as an unknown field, an orphan with W22, as 0521 S4 showed for
  `declaration`. No new code expected.
- **S4.** `--target portable` (0447 S5): an edition its protoc's enum
  lacks (`EDITION_2026` in `edition_removed`) is redacted as any enum
  value is. Shown by a test if the stock protoc allows one.
- **S5. Histories.** None is rewritten, as 0521 S6: a history stores
  prototext's text, which protoback's output does not enter. A `.proto`
  tree rendered from a history changes at its next rendering, in the
  files whose options hold `feature_support`.
- **S6.** The record: 0028 finding 1, 0018's table, 0438 N3 and 0439's
  measured outcome say `feature_support` is rendered since this spec.

## Alternatives considered

- **Keep it an orphan (`///`), visible but not live.** Visible, but the
  round trip still fails and the rendered feature set still accepts uses
  its original refuses: the check is the point of the option.
- **Leave it out (today).** Silent, and the only built-in option stored at
  runtime retention, valid in the output, and lost without a trace.

## Test plan

1. A custom feature set, written by hand, with `feature_support` on a
   feature field and on a feature enum value: rendered, compiled back, the
   descriptors equal (G1). The rendered set used from an edition 2023
   file with a feature introduced in 2024: refused, as the original.
2. `descriptor.proto` (protoc's), rendered and compiled back: the two
   sets equal, retained options kept (with 0521, nothing left).
3. A variant without the field: the orphan and W22 (G2, S3).
4. The suite: the tests whose fixtures hold `feature_support`
   (`custom_features`, `instantiate`, the vendored `descriptor.pb`s)
   change where they compare text; each change stated.
5. A descriptor without it: today's text (G3).

## Measured outcome

2026-12-03, protoc 36.2, tests in `protoback/tests/suite/test_feature_support.rs`.

1. The feature set (a feature field and a feature's enum value, each with
   `feature_support`) round trips byte for byte; the rendering refuses,
   as the original, the feature in an edition 2023 file.
2. protoc's `descriptor.proto`, with and without the retained options:
   byte for byte, nothing left behind (with 0521).
3. A variant without the field: W22, the two options written as orphans
   `<22> = …` and `<4> = …`; via text, skipped with T4, as 0521's case.
4. The suite: 408 tests unchanged but the stock variant's; none compared
   text holding `feature_support` (G3).
5. S4 not shown: protoc 36.2 knows every edition `descriptor.proto`
   names, so no stock run redacts one.
