<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0535 — retention: twins, the same file but for its source-only options

Status: implemented
Implemented in: 2026-12-05
App: git-seriate-fdp
Refs: docs/specs/0531-snapshots-that-keep-source-only-options.md (S3's
        candidates, which twins replace; S6's eighth column; S7's summary),
      docs/specs/0513-elements-the-default-comparator-for-descriptors.md (equal
        by elements: what candidates were paired by, and why it is too loose
        here),
      docs/specs/0523-assumed-source-only-features.md (the empty
        `features {}` protoc leaves when it strips),
      a downstream consumer's notes of 2026-12-04 and 2026-12-05 (the
        finding, the suggestion, its take), Fable's review of 2026-12-05
        (`json_name`, custom options' payloads, the looser key, tests on
        protoc's output)

## Background

0531 S3 counts a *candidate* as evidence that a snapshot strips: a copy of
one of its files, at the same path in another snapshot, equal by elements,
that sets a source-only option. Equal by elements ignores options,
editions and features, so a candidate can be another version of the file.

Measured on a downstream store (its note of 2026-12-04, counts only): all
9 of its "keeps with a lacking candidate" pair different versions, over 18
distinct files:

- another edition (2023, 2024, 2026), where features move in and out of
  being written explicitly;
- a later revision of `descriptor.proto` declaring more extensions in its
  ranges.

None was the same file with and without its source-only options. The same
blind spot can make a snapshot `strips` because another version of one of
its files sets an option; how many of its 146 `strips` rest on such pairs
alone is not known.

The name says nothing of what the thing is either (the user's call,
2026-12-05): it becomes *twin*.

## Goals

- **G1.** A copy counts as evidence only if it is the same file but for its
  source-only options: what protoc's stripping would give.
- **G2.** One name, *twin*, in the code, the output and the docs.

## Non-goals

- **N1.** Changing `keeps`: it depends on the snapshot alone (0531 S4).
- **N2.** Changing traces: they stay as 0531 S3 states them.
- **N3.** Renaming `advise`'s candidates: another notion, untouched.

## Specification

- **S1. The twin key.** Per distinct blob, computed once (as the elements
  digest is today, which it replaces in `retention`): a SHA-256 of the
  `FileDescriptorProto`'s wire with
  - every source-only option field removed, at every level 0531 S2 reads
    (file, message, field, enum, value, service, method, oneof, extension
    range, and each `features`), by field number, unknown fields and
    extensions included, retention from 0531 S1's union;
  - then every options or `features` message left empty removed, innermost
    first, `ExtensionRangeOptions` included (its declarations and
    verification are source-only): the empty `features {}` protoc leaves
    (0523) and an options message holding nothing else must not tell a
    stripped copy from a full one;
  - `source_code_info` removed: whether a set carries it is a build flag,
    not a version;
  - a field's `json_name` removed where it equals the default derived from
    the field's name, kept elsewhere: a descriptor set carries it on every
    field, the C++, Java and Python generators embed it only where the
    source wrote it; an explicit one is part of the version;
  - `syntax = "proto2"` removed: protoc omits it for proto2, another
    producer may write it;
  - written in one form, so that two serializers of the same file agree:
    - fields sorted by number, stably, in every message the reader
      understands (the descriptor's own and the options messages,
      `FeatureSet` included): repeated values of one field keep their
      order, which is declaration order and part of the version;
    - repeated scalars written unpacked, whichever way they came (the
      descriptor's only ones: `public_dependency`, `weak_dependency`,
      `FieldOptions.targets`), and varints in their shortest form: free
      in the same pass, though probably never needed;
    - a payload the reader cannot interpret (a custom option's value,
      bytes) kept as it came, moved whole with its field.

  Everything else stays: the edition, any other syntax, every non-source-only
  option, every element. Two copies with the same key are the same version
  but for their source-only options.
- **S2. A twin** of a file F of snapshot S: a copy at the same path in
  another snapshot of the store, with F's twin key, that sets a source-only
  option. It replaces 0531 S3's candidate everywhere: the evidence for
  `strips`, its count, and the eighth `--states` column (a `keeps`
  snapshot's files lacking an option their twin keeps).
- **S3. The rename.** *candidate* becomes *twin* in `retention.rs`
  (`Verdict::twins`), the `--states` help, the summary (`strips: N on twins
  (M on one only)`, `keeps with a lacking twin: N`), the tests, and 0531 S3,
  S6, S7 (a pointer to this spec). Columns are positional: no column moves.

## Alternatives considered

- **Equal by elements plus the same edition:** misses the other measured
  case, a revision differing in non-source-only options, and any future
  one; the key compares everything but what stripping removes.
- **Decoded comparison (descriptor equality, options normalized):** the
  same verdict on one compiler's output, with a parser the module doesn't
  have; the wire is what `retention` already reads by field number.
- **Keeping the name:** "candidate" reads as "a possible match"; the copy
  is evidence, and under S1 it is exactly a twin.

## Limits

- A custom option's value is opaque (S1), and stripping may rewrite it
  beyond the removed fields: a source-only field of the option's message
  type removed inside it, several statements setting one message option
  merged into one occurrence, its fields reordered. Such a pair has no
  twin. Fewer twins, never a wrong one: such a `strips` becomes `unknown`.
  Its cost is counted (Measured outcome); normalizing inside custom
  options (their message types are read from the store, as 0531 S1 reads
  declarations) is the remedy if that count is high.
- A revision differing only in source-only options (e.g. only more
  declarations) is indistinguishable from a stripped copy: it is a twin.

## Test plan

Every pair built with a real protoc, in both forms (options retained;
stripped as a generator embeds them), never bytes we wrote: G1 claims what
protoc's stripping gives.

1. 0531's tests, renamed, pass: `descriptor.proto` built with
   `--retain_options` and as embedded in a binary are twins (`strips`, one
   twin); the `proto2` package variant gives the same.
2. Another edition of the same file, setting a feature explicitly: not a
   twin (the snapshot is `unknown`, a `keeps` snapshot counts no lacking
   twin).
3. A revision adding a non-source-only option beside a source-only one:
   not a twin.
4. A file whose only file-level features are source-only, kept in one set,
   stripped in another (an empty `features {}` left): twins.
5. The same set with and without `source_code_info`: twins.
6. The same file written in another form: fields out of number order, an
   extension written last (as a serializer that doesn't know it writes
   it): twins.
7. A file with fields, as a set and as embedded by the C++ generator:
   twins (`json_name`).
8. A field whose explicit `json_name` differs from the default, in one
   revision and not the other: not twins.
9. A custom message option set by two statements out of number order, and
   a custom option whose message type has a source-only field: the verdict
   the test finds, stated in the spec (no twin expected, the limit).
10. An edition 2024 file with `import option`: twins; if the embedded
    copy drops `option_dependency`, S1 removes it too.
11. The summary and `--states` say *twin*, never *candidate*.

## Measured outcome

2026-12-05, protoc 36.2, x86_64-linux. Implemented in
`git-seriate-fdp/src/retention.rs` (`twin_keys`: one walk over the
descriptor's own structure, the same wire reader; no new dependency); the
elements digest is no longer computed there.

- **Tests** (`git-seriate-fdp/tests/retention.rs`), every pair built by
  protoc, a C++ embedding taken from the `.pb.cc` protoc's C++ generator
  writes: 0531's nine pass with twins; 1 to 11 pass, 6 on protoc's
  output with its file-level fields rotated.
- **`json_name`, measured:** with S1's `json_name` rule disabled, a kept
  set and the C++ generator's embedding of the same file are no twins
  (test 7 fails); with it, twins. The embedding carries `json_name` only
  where the source wrote it.
- **`import option`** (edition 2024): a kept set and its C++ embedding are
  twins as S1 stands; nothing to remove.
- **Inside a custom option's value** (test 9), the stated limit, as Fable
  expected: a message option set by two statements out of number order,
  and one whose type has a source-only field set, give no twin; the
  looser key pairs both, and the summary's new line counts them (`files a
  looser key would twin (custom options' values dropped)`).
- **The downstream store** (220 snapshots, its host, one run each):

  | Build | Wall | Peak RSS |
  |---|---|---|
  | before twins (0531) | 88–93 s | 1.03 GB |
  | twins, two walks | 130.6 s | 1.06 GB |
  | twins, one walk | 90.0 s | 1.06 GB |

  The first twins build walked each distinct descriptor twice (the twin
  key, then the looser one) and allocated per field: 40 % slower, past
  the 10 % this spec set. One walk now computes the looser key in the same
  pass, and only for descriptors at a path where some copy keeps an
  option; every other descriptor gets one walk and one hash. Summary, the
  same under both twins builds: 46 keep, 138 strip (41 on one twin only),
  36 unknown; 0 keeps with a lacking twin (its 9 lacking candidates were
  all other versions); 8 of its 146 former `strips` now `unknown`, all
  framed sets; 1 file the looser key would twin.
- **Its profile** (one walk): the twin keys 0.9 %, the deduplicating
  SHA-256 1.3 %; reading the snapshots' items, git decoding pack entries
  (zlib, delta chains), about 90 %. Neither a cache of keys nor git's blob
  ids in place of the SHA-256 would pay.
- **Local stores** (1,476 and 14,883 snapshots of a corpus run, this
  machine): the four builds (before twins, two walks, a lazy variant, one
  walk) give the same summaries, but show no difference beyond the host's
  noise: few distinct descriptors, none keeping an option; under `perf`
  the twin walk is under 0.5 %, reading objects dominates.
