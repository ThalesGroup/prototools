<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0523 — source-only features a descriptor lacks: assumed, as the caller declares

Status: implemented
Implemented in: 2026-12-03
App: protoback (render)
Refs: docs/specs/0447-output-targets-and-profiles.md (S5b: `--target
        portable` writes `enforce_naming_style = STYLE_LEGACY`, W30; S6:
        profiles);
      docs/specs/0458-protoback-export-used.md (the visibility defaults
        `--export-used` computes with, W32);
      docs/specs/0521-extension-range-declarations-rendered.md (source
        retention: stored or not depends on the producer);
      docs/specs/0522-feature-support-rendered.md (`feature_support`: a
        feature's first edition)

## Background

Two features of `FeatureSet` are source-only (`retention =
RETENTION_SOURCE`, protobuf 36.2): `enforce_naming_style` and
`default_symbol_visibility`. A compiler strips them from the descriptors
it embeds. A file that set them to compile renders, from a binary, to a
file the same compiler refuses:

- an edition 2024 file with a name outside the 2024 style, which set
  `option features.enforce_naming_style = STYLE_LEGACY;`: protoc names the
  way out in its error;
- an edition 2026 file (default `STRICT`) with a nested symbol written
  `export`, which set `default_symbol_visibility` to a laxer value:
  "cannot be `export` with STRICT default_symbol_visibility".

Measured downstream (counts only): of 2,881 edition 2024 renderings, 115
fail on their own content and 134 through an import of one of those; 245
of the failures are the naming style, 4 the visibility, through one
edition 2026 file. No copy of the failing files carries either feature;
no choice of snapshot brings them back.

Nothing in a descriptor says whether the source set the opt-out or the
original compiler did not check. What is known is that the file needs the
setting to compile today. The user's choice: the caller declares the
value to assume; the renderer writes it, marked as assumed, and infers
nothing.

`--target portable` already does this for one feature with a fixed value
(0447 S5b, W30): every edition 2024+ file written as editions, not
setting the naming style, gets `STYLE_LEGACY`.

## Goals

- **G1.** A caller can declare, per feature and per edition, a value to
  assume for a source-only feature a file's descriptor lacks; protoback
  writes it in that file, marked, and counts it.
- **G2.** A feature the descriptor holds is never overridden; a feature
  of runtime retention is never assumed.
- **G3.** Without a declaration, output is byte for byte today's.
- **G4.** One mechanism: `--target portable`'s naming rule becomes a
  declaration the target makes, its output unchanged but for the mark.

## Non-goals

- **N1.** Inferring the setting (from the names, from what protoc would
  check). It would copy the compiler's rules into the renderer, and they
  would drift.
- **N2.** A warning for a file that may need a declaration but has none.
  Knowing it needs protoc's naming and visibility checks: N1.
- **N3.** A scope finer than the edition (per producer, per file). A
  front end runs protoback per producer if it wants that.
- **N4.** Source-only features of language feature sets (extensions of
  `FeatureSet`, such as `pb.cpp`): S1 takes fields of `FeatureSet`
  itself. None was measured missing; a later spec if one is.

## Specification

- **S1. The declaration.** `--assume-feature [EDITION:]FEATURE=VALUE`,
  repeatable; profile key `assume_feature`, a list (0447 S6). `FEATURE`
  is a field of the variant's `FeatureSet`; `VALUE` a name of its enum;
  `EDITION` an edition name as the input writes it (`2024`, `2026`).
  Without `EDITION`, every edition where the feature exists (S3). A
  declaration with an edition wins over one without, for its edition; two
  declarations for the same feature and edition: an error. protoback is
  a binary with no library entry point: the flag and the profile are the
  only ways in.
- **S2. Checked.** The form `[EDITION:]FEATURE=VALUE` before reading the
  input; the rest once the descriptor in use is known (it may be inferred
  from the input), before rendering; each refusal a usage error (exit 2): a
  `FEATURE` not in the `FeatureSet` of the descriptor the output is
  compiled against (the variant's; under `--target portable`, protoc's),
  or whose field is not `retention = RETENTION_SOURCE` there (G2); a
  `VALUE` not in its enum; an `EDITION` that descriptor doesn't name; two
  declarations for one feature and edition. The retention is read from
  that descriptor, not listed in code.
- **S3. Where it applies.** A file written as editions (not proto2 or
  proto3 output), its edition at least the feature's
  `feature_support.edition_introduced` in the variant's
  `descriptor.proto` and before its `edition_removed` if any, whose
  `options.features` lacks the feature. A feature with no
  `feature_support` there (an older or trimmed variant): every file
  written as editions. A file whose descriptor sets the feature keeps its
  value, and nothing is written (G2). The rule is blanket: every such
  file gets the line, whether its content needs it or not (N1), and W38
  counts lines written, not files that needed one. It reads the
  variant's descriptor only, not 0522's rendering: implementing it after
  0522 is a convenience, not a dependency.
- **S4. The line and the mark.** `option features.FEATURE = VALUE;` among
  the file options, as 0447 S5b writes it today, followed on the same
  line by `// assumed: not in the descriptor (--assume-feature)`. A new
  warning code, W38, squashed per run like W30: "'FILE': option
  features.FEATURE = VALUE assumed: not in the descriptor".
- **S5. What it feeds.** An assumed `default_symbol_visibility` is the
  file's default where `--export-used` reads it (0458;
  `render/export.rs`), in place of the edition's: the keywords written
  agree with the line written.
- **S6. Binary output** (`-b`, `--schema-db-out`): the descriptor keeps
  the input's options, as 0447 S5b; the assumed line is in the text only.
- **S7. `--target portable`** declares `enforce_naming_style=STYLE_LEGACY`
  for every edition where it exists, as S1 would, overridable by the
  caller's own declaration for that feature. W30 stays its code; the
  line gains S4's mark. Its existing tests change by the mark only.
- **S8. The round trip,** stated in `protoback --help` and the man page.
  Without a declaration, it is as before: the rendering compiles back to
  the input's descriptor. A declaration is the caller's way to get files
  that compile, and a file whose descriptor lacked the feature changes:
  - compiled without retained options, its descriptor may differ from the
    input's by an empty `features {}` (protoc strips the feature, not the
    `features` holding it), where the source never set a source-only
    feature; a file that did already has it, and comes back byte for byte;
  - compiled with retained options, it differs by the features assumed;
  - an assumed `default_symbol_visibility` can make the file more
    permissive than its source (symbols its author kept local become
    usable by importers); it cannot make a file fail.

  The mark is a comment: a rendering read again as source (protoc with
  retained options, or protoback's text input) carries the feature as if
  stored. The assumption is visible in the rendering and nowhere after it.
- **S9. Stored features, written.** `features_block` wrote six features
  by name and the custom ones: a source-only feature the descriptor kept
  (retained options) was dropped, and G2's "kept" did not hold. Every
  field of the descriptor's `FeatureSet` it sets is now written, by that
  descriptor's names.

## Alternatives considered

- **The renderer infers the setting** (N1).
- **A flag in the downstream compiler** to skip the checks: the output
  compiles with one binary only.
- **A fix-up list downstream:** kept by hand, for one corpus.
- **Rendering in an older edition:** the features' defaults differ;
  every resolved feature would have to be written out.
- **A file-level scope in the declaration:** N3; the caller would find
  the files by compiling and keep the list current, a fix-up list again.
- **Narrowing to the files with a trace** (a possible later option, not
  this spec): in a stripped descriptor, an empty file-level `features {}`
  shows the source set some source-only feature there. Seen with one
  compiler, undocumented, it shows only when that feature was the sole
  one set there, and not for an opt-out set on an element; a guarantee to
  compile cannot rest on a condition that may miss a file.

## Test plan

1. An edition 2024 file, one message name outside the 2024 style, setting
   `enforce_naming_style = STYLE_LEGACY`; compiled without retained
   options. Rendered without a declaration: today's output, protoc
   refuses it. With `--assume-feature enforce_naming_style=STYLE_LEGACY`:
   the line, marked, W38; protoc compiles it; compiled again, the
   descriptor equal to the input's.
2. The same compiled with retained options: the stored value, unmarked,
   whatever the declaration (G2).
3. An edition 2026 file with a nested symbol another file uses, set
   `export` under a declared `default_symbol_visibility=EXPORT_TOP_LEVEL`
   for `2026`: compiles; with `--export-used`, the keywords as with that
   default (S5).
4. S2's refusals: a runtime feature (`field_presence`), an unknown value,
   an unknown edition, a duplicate.
5. `--target portable`: its tests, changed by the mark only (S7); a
   caller's declaration for the naming style replaces the target's.
6. Downstream, by prototools: the 249 failing files compile, with the
   declarations stated.

## Measured outcome

2026-12-03, protoc 36.2, tests in `protoback/tests/suite/test_assume_feature.rs`
and `protoback/tests/portable.rs`.

1. Naming, edition 2024, stripped: refused by protoc without a
   declaration; with it, the line marked, W38, compiled, the descriptor
   byte for byte the input's.
2. Retained: the stored `STYLE_LEGACY` written unmarked (S9), a
   declaration of `STYLE2024` ignored; byte for byte with retained options.
3. Visibility, edition 2026: refused without; a declaration for `2024`
   changes nothing; for `2026`, marked, and the files compile. Round trip:
   `b.proto`, which had no `features`, gains an empty one (S8).
   `EXPORT_ALL`, the most permissive value, compiles the same files.
4. S2's five refusals, exit 2.
5. `--target portable`: the line gains the mark, W30 kept; a caller's
   declaration for the naming style replaces it (W38, no W30). Under
   portable the features are read from protoc's descriptor, the output's
   compiler; the vendor descriptor of that test has none.
6. Downstream counts: asked of prototools.
