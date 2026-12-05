<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0531 — snapshots that keep source-only options, and those that strip them

Status: implemented
Implemented in: 2026-12-04
App: git-seriate-fdp
Refs: docs/specs/0521-extension-range-declarations-rendered.md (declarations rendered when
        stored),
      docs/specs/0523-assumed-source-only-features.md (S2: retention read from the
        descriptor in use; the empty `features {}` trace),
      docs/specs/0513-elements-the-default-comparator-for-descriptors.md (equal by elements),
      docs/specs/0517-dominance-arrows-in-the-highs-phase.md (G4: reports give counts, no
        identities),
      Fable's notes of 2026-12-03 and 2026-12-04 (the request, its five points, the
        trace as evidence, its review), a downstream consumer's notes of 2026-12-04
        (its hand procedure, the output it wants, its take on this draft)

## Background

protoc strips options marked `retention = RETENTION_SOURCE` from the
descriptors compilers embed in binaries; descriptor sets built with
`--retain_options` keep them. A corpus mixing both holds a full and a
stripped copy of the same files. The element comparator rightly finds them
equal, so at an equal date either can end up last, and the stripped one can
hide the full one. It happened on a downstream corpus: separating the
snapshots that keep into a lineage of their own, read first, brought its
pairs against build order from 7.9 % to 2.0 % and lost no element.

The split is by what a producer keeps, not by container: one binary can
embed both kinds of set. Measured there (counts only): executables 0 of 73
keep; framed sets 27 keep, 20 strip, 28 unknown; of the 20, 16 rest on one
candidate file. The consumer states its 27 by hand today: a `git grep` on
the snapshot store for five built-in options by name and one custom
extension by number, piped into `lineage set --from -`. It found the 27,
but the list is one corpus's, and a line matching anywhere counts.

## Goals

- **G1.** Per descriptor: the source-only options it sets, read
  semantically, retention taken from the schema.
- **G2.** Per snapshot: `keeps`, `strips` or `unknown`, with the evidence
  for `strips` counted by kind.
- **G3.** An output a front end states lineages from, and one it reviews
  before stating.

## Non-goals

- **N1.** Deciding lineages: whether `keeps` snapshots get one, its name,
  its place in the reading order, stay the front end's.
- **N2.** Stating them at extraction (`extract` writing the statement):
  perhaps later, behind an option.

## Specification

- **S1. Which options are source-only.** Read from the schema, as 0523 S2
  reads features, as a **union**: a field of an options message
  (`FileOptions` … `ExtensionRangeOptions`, `FeatureSet` included) is
  source-only if any copy of `descriptor.proto` in the store, or ours, has
  its own `FieldOptions` say `retention = RETENTION_SOURCE`; an extension,
  if any of its declarations in the store does, by extendee and number. No
  list in code. A corpus holds many copies of several versions, and an old
  one says nothing of an option added after it. Stripped copies count: the
  `retention` mark is itself kept (checked: `descriptor.proto` compiled
  without `--retain_options` carries all five marks). Features count:
  `enforce_naming_style` and `default_symbol_visibility` set in a file are
  evidence for `keeps` like any other.
  - A copy of `descriptor.proto` is recognized by its content, not its path
    or name: a file whose package is `google.protobuf` or `proto2` (the
    variant some corpora compile against, whose options messages are
    `proto2.FileOptions` …, the namespace protoback's built-in variant
    already knows) and which declares the options messages. Options
    messages are taken by their role under either package, when reading a
    file's options and when matching an extension's extendee. A store may
    hold unrelated files named like it.
  - Disagreements are counted: a field or extension marked source-only in
    one copy and declared otherwise in another that has it. Expected none
    for built-in fields; for a custom extension, the mark may come later,
    and a snapshot older than it then reads `keeps` although its producer
    strips: a stated limit.
- **S2. Per descriptor.** The source-only options a file sets, found in its
  options messages at every level (file, message, field, enum, value,
  service, method, oneof, extension range, and the `features` of each), by
  field number, unknown fields included. Not text matching.
- **S3. Per snapshot,** the user's three states:
  - `keeps`: at least one file sets a source-only option;
  - `strips`: no file sets one, and there is evidence one was removed, of
    two kinds, counted apart:
    - *candidates*: files of the snapshot with, at the same path in
      another snapshot of the store, a copy equal by elements that sets
      one; their number is reported, one candidate being weak evidence.
      Elements are compared by a digest computed once per distinct blob.
      Superseded by spec 0535: equal by elements paired other versions of
      a file; a *twin* is the same file but for its source-only options,
      and the output says twin wherever it said candidate;
    - *traces*: files with an empty file-level `features {}`, which protoc
      leaves when it strips a file whose only features were source-only
      (0523: seen with one compiler, undocumented, absent when another
      feature is set beside it). File-level only: an empty `features {}` on
      a message or a field is not counted. The only evidence possible for
      those two features, which no copy anywhere keeps;
  - `unknown`: no file sets one and there is no evidence of either kind.
    Absence proves nothing.
  - A snapshot that keeps and has a candidate lacking its option is
    `keeps`, and the case is counted: it contradicts "all or nothing per
    producer run", an observation, not a property of protobuf.
- **S4. Which verdicts are stable.** `keeps` depends on the snapshot and
  the schema reading only; `strips` and `unknown` depend on the rest of the
  store: a fuller copy arriving later turns `unknown` into `strips`. Front
  ends act on `keeps` only. With S1's union, a custom extension declared
  source-only in a later snapshot can turn an old `unknown` or `strips`
  into `keeps`; it then shows in S7's counts.
- **S5. The corpus.** Snapshots are read from the store
  (`refs/seriate/snapshots/`), not from the lineages: new snapshots are on
  no branch until a settle. Candidates are sought in the whole store.
- **S6. The commands,** `git seriate-fdp retention`:
  - `retention --keeps-as <lineage>`: the `keeps` snapshots as `<identity>
    <lineage>` lines, ready for `git seriate lineage set --from -`; by
    default only snapshots in no lineage yet (`--all` for every one), since
    another producer's sets may keep too and be stated first;
  - `retention --states`: per snapshot, machine-readable, read-only, one
    tab-separated line, every field present (`-` when empty): identity,
    state, the lineage holding it, the candidate count, the trace count,
    the first evidence (path, then the option: a built-in by its field
    name, an extension by its full name with its number in parentheses),
    and, for a `keeps` snapshot, the count of its files lacking an option
    that an element-equal copy elsewhere keeps (S3's case, per snapshot,
    added at the consumer's suggestion after its ready check);
  - identities go to standard output only, which the caller asked for,
    about its own store; no option hides them.
- **S7. The summary,** on standard error, counts only (0517 G4: no
  identity in a report, a log or a test fixture): per state; per kind of
  evidence; how many `strips` rest on one candidate, how many on traces
  alone; how many `keeps` have a lacking candidate; S1's disagreements;
  **how many lineages hold both `keeps` and `strips` snapshots**, the harm
  this check exists for; and how many `keeps` snapshots `--keeps-as`
  skipped as already stated (a `keeps` snapshot in a mixing lineage is
  otherwise skipped in silence: the original fault).

## Alternatives considered

- **A fixed list of option names and numbers (the consumer's procedure):**
  right on one corpus, blind to another's custom source-only options, and
  stale when `descriptor.proto` adds one.
- **Text matching on the rendered files:** a line starting with an option's
  name counts anywhere in the file; the options messages, read by number,
  cannot be mistaken.
- **Splitting by container (sets against executables):** wrong: one binary
  embeds both kinds of set.

## Test plan

Public inputs only, from protobuf's own files:

1. `descriptor.proto` as a set built with `--retain_options` (`keeps`: its
   extension ranges' declarations), as embedded in a released binary beside
   it (`strips`, one candidate), and the binary alone (`unknown`); and the
   same set with its package renamed `proto2`: the same verdicts.
2. An edition 2024 file setting only `enforce_naming_style`, compiled
   without retained options, alone in its snapshot: `strips` on a trace,
   no candidate.
3. A custom extension declared `retention = RETENTION_SOURCE` in the
   corpus: a file setting it is `keeps`; nothing in code names it.
4. A snapshot keeping one option and lacking another's on a candidate:
   `keeps`, the case counted.
5. `--keeps-as` skips a snapshot already stated in a lineage, unless
   `--all`; its output fed to `lineage set --from -` states the rest.
6. The summary holds no identity.
7. A store whose only `descriptor.proto` is a stripped copy reads the five
   built-in options as source-only; two copies of different versions, one
   lacking a field, give the union.
8. A lineage holding one `keeps` and one `strips` snapshot: the summary
   counts one mixing lineage; `--keeps-as` skips the stated one and counts
   it.
9. A snapshot `unknown`, then `strips` once a fuller copy is added; a
   `keeps` snapshot unchanged by any addition.
10. A null run on released code: protoc's `libprotobuf` (where protoc's
    own descriptors are linked from), extracted: no `keeps`; one would be a
    bug or a finding. Skipped where the library cannot be located.

## Measured outcome

2026-12-04: `git-seriate-fdp/tests/retention.rs`, the ten cases above in
nine tests, pass in 0.24 s, on protoc 36.2's own files. The null run
extracted `libprotobuf.so` (protoc's binary holds no descriptor: it links
them): no `keeps`. Implemented in `git-seriate-fdp/src/retention.rs`: a
wire reader of its own, by field number, unknown fields and extensions
included; no new dependency.

On a downstream store of 220 snapshots (its ready check, 2026-12-04):
46 keep, 146 strip (38 on one candidate only, none on traces alone), 28
unknown; 9 keeps with a lacking candidate; no disagreement between
copies. Mixing lineages 0 on the store as it stands, 1 on a copy with the
statements from before its 27 were moved; there, `--keeps-as` proposed
exactly the 27 it had stated by hand. The 73 executables, which its hand
test only called "not keeping", read `strips` on candidates. About 90 s
and 1.03 GB of memory per run.
