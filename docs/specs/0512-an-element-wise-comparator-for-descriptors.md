<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0512 — an element-wise comparator for descriptors, selectable

Status: implemented
Implemented in: 2026-12-01
App: seriation, git-seriate, git-seriate-fdp
Refs: docs/seriation/design.md (phase 3, the comparator, the window),
      docs/specs/0450-git-seriate-a-history-from-snapshots.md (S2: the
        comparator a plugin hands the engine),
      docs/specs/0454-advise-what-a-history-of-descriptors-cannot-hold.md
        (`advise`'s own element test, inventory below),
      docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (G6: the default changes only on measurements; step 2: combining
        arrows across files, not this spec's),
      docs/specs/0510-the-sort-s-phases-by-name-and-a-given-start.md
        (`--phase`, through which it is measured; S7, the record's lines);
      seriate-tuto `docs/specs/0008-lineage-policies.md` (its strict
        evidence; S49, the figures) and
        `stash/notes-for-fable/note-for-fable-2026-12-01-strict-containment-definition.md`
        (the definition S1 takes, read from `probe/g2b.py`, `elements()`
        and `direction()`)

## Background

"Containment" means two things today:
- **phase 3** directs a pair of a file's versions with `LinesChars`, on
  the text the history stores: B is later when B can be made from A by
  inserting lines, and characters within lines;
- **seriate-tuto's strict evidence** directs it on a descriptor's
  elements: B contains A when every element of A is in B, and B has
  more. On its bench it orders about half the pairs, right on 0.999 of
  them.

On the one chain read by hand, the text test directed 40 pairs the
element test doesn't (24 against the truth), and left 58 of 146 strict
containments undirected. Measured through 0510 (seriate-tuto 0008 S49,
ten seeds, dates ±30 days; all scored pairs / same-line pairs), phase 3
is the weak phase: dates 0.889 / 0.884, then containment 0.895 / 0.873.
Run after interleaving, it ends below dates: 0.882 / 0.835.

The user proposes that, when descriptors are sorted, containment mean
one thing throughout the tools.

### Where the tools test containment today (inventory)

1. **The sort's phase 3** (`seriation/src/state.rs`, `build_edges`):
   `LinesChars` (`seriation/src/text.rs`), the only comparator, also for
   descriptors (`git-seriate-fdp/src/lib.rs`, `kit`). It reads the
   canonical stored form: the descriptor rendered as prototext's
   annotated text. `git seriate score` (0507) builds the same graph.
2. **`advise`, "backward" moves** (`git-seriate-fdp/src/advise/decide.rs`;
   spec 0454): between two files that share symbols under different
   names, the older is kept when:
   - the newer's symbols are a subset of the older's;
   - the older has symbols defined nowhere else;
   - every top-level definition of the newer is identical in the older.

   Symbols are full names: messages, nested ones included, enums and
   their values, services and extensions. A definition is a top-level
   message, enum, service or extension, in a canonical text (every field
   set, by number, `json_name` left out; `advise/fdp_info.rs`). That is
   an element test already, at the granularity of top-level definitions.
3. **`advise`, versions of one file** (same descriptor name): no
   containment. The newest by build time is kept; the others are pruned
   as copies (identical canonical text) or as versions.
4. **Equality only, no containment:** the meeting of a snapshot with its
   history's (0500), `compact`'s item held again (0501), the
   canonicalizer, and the store's blob identity.

## Goals

- **G1.** A comparator for descriptors that directs a pair by their
  elements, by seriate-tuto's definition of strict evidence (S1),
  supplied by `git-seriate-fdp`. The `seriation` library knows no
  protobuf.
- **G2.** Selectable, not the default: `settle --comparator elements`,
  and the same on `score`. `LinesChars` stays the default, and the only
  comparator for anything that isn't a descriptor.
- **G3.** The window becomes its own setting on the command line, so
  that each comparator can be measured with and without it.
- **G4.** It answers only what the definition decides: "A before B",
  "B before A", or nothing. Never a guess.

## Non-goals

- **N1.** Changing the default comparator. That waits for measurements
  and the user's decision (0506 G6).
- **N2.** Combining the arrows of several files into a decision on two
  snapshots. Phase 3 counts one edge per file; the strict relation needs
  every directed file to agree. That is 0506 step 2's question.
- **N3.** Changing `advise`. Whether its backward test should take the
  same definition was deferred by the user (Questions answered), not
  settled here.

## Specification

- **S1. The definition: seriate-tuto's strict containment of elements,
  exactly.** It is the one with measurements behind it: on seriate-tuto's
  bench it decides 0.507 of the pairs of source states, right on 0.999.
  - **A version's elements** are a set of tuples, read from its
    `FileDescriptorProto`:

    | element | its identity |
    |---|---|
    | message | `("message", qualified name)` |
    | field | `("field", message's qualified name, name, number, type, type_name, label)` |
    | enum | `("enum", qualified name)` |
    | enum value | `("value", enum's qualified name, name, number)` |
    | service | `("service", package, name)` |
    | method | `("method", package, service name, name, input type, output type)` |

    A qualified name is the package, then each enclosing message, joined
    by `.`. Nested messages and enums are walked recursively. A map
    field's entry message is a nested message like any other. A field
    is identified by all of its name, number, type, type name and label
    together: a rename that keeps the number, or a change of type or
    label, removes one element and adds another.
  - **Ignored,** so never compared:
    - every option (file, message, field, enum, service, method),
      `json_name`, `deprecated`, `packed` and `go_package` included;
    - comments, source info, and the order of declarations;
    - imports, `syntax` and `edition`;
    - extensions, top-level and nested;
    - `oneof` declarations and a field's oneof membership;
    - `reserved` ranges and names;
    - a method's streaming flags;
    - `proto3_optional`.
  - **Directed:** B contains A when A's elements are a strict subset of
    B's: B only adds, and A is the earlier. Likewise the other way.
  - **Undirected in every other case:**
    - equal element sets (the two differ only in what is ignored);
    - neither set contains the other: something added and something
      removed, a rename included.

  The comparator is only asked about two different versions of one
  file. The sort already gives a pair of equal versions its edge each
  way without asking (design.md, phase 3), as seriate-tuto doesn't
  compare identical bytes. "One file" is the sort's: one item path.
  seriate-tuto matches files by descriptor name. The two differ only for
  a `~N` copy, which shares its name with another path. Which pairs are
  compared is the sort's business, not the comparator's.

  Its known failure, as in seriate-tuto's use: a deletion along the
  true history directs the pair the wrong way. That is why it is
  evidence, not truth.
- **S2. The answers.** The comparator answers with `seriation`'s four:
  - `FirstInSecond` / `SecondInFirst` when S1 directs the pair;
  - `Incomparable` when S1 leaves it undirected, equal element sets
    included, and when either side doesn't parse.

  It never answers `Equal`. In the sort, `Equal` puts an edge each way;
  S1 leaves equal element sets undirected, and so no edge.

  It is symmetric by construction, its answer for (a, b) the mirror of
  (b, a). That keeps the graph independent of the load order, as
  `LinesChars` does today.
- **S3. Its input.** The canonical stored form, parsed back by the
  renderer (`FdpRenderer::parse`) into a `FileDescriptorProto`, whose
  elements are then read as S1 says. A version that doesn't parse is
  counted, and the count is reported with the phase's comparisons.
- **S4. Its cost.** Each version is parsed once per file, not once per
  pair:
  - the comparator caches each version's elements, keyed by its bytes'
    digest;
  - `seriation::Comparator` gains a method with a default that does
    nothing, `end_file(&self)`, which `build_edges` calls after each
    file, as it drops that file's contents;
  - the element comparator empties its cache there, so memory stays at
    about one file's versions, as the contents do.

  A comparison is then a set inclusion, cheaper than `LinesChars`'s
  linear walk, after one parse per version. The parse is the cost to
  measure.
- **S5. The window.** `settle --window DAYS`, and `none` for no window,
  sets `Settings::window` for either comparator. The default stays 30
  days. The same option goes on `score`.
- **S6. Selection and record.** `settle --comparator text|elements`, and
  the same on `score`; `text` by default. A run with a non-default
  comparator or window adds `sort comparator: elements` and
  `sort window: N days` (or `none`) to the history's record, beside
  0510 S7's lines.

## Alternatives considered

- **The element comparator as the default.** It changes every history
  settled after it. 0506 G6 wants it measured first, which `--phase` and
  this option allow.
- **Parsing in the library.** It would put protobuf in `seriation`,
  which 0450 G1 keeps generic.
- **A comparator that guesses when the definition doesn't decide** (by
  size, by element count). That is what makes the text test direct pairs
  wrongly (Background). G4 refuses it.
- **Variants of S1, kept for later, each to be measured against S1
  first** (seriate-tuto's note, section 6; none has been tested):
  - **Counting more elements:** extensions, oneofs, a method's streaming
    flags. They change protocol behavior; today they don't count.
  - **Counting `reserved` ranges and names:** a field replaced by a
    `reserved` entry is a deletion that announces itself, and deletions
    are S1's one known failure. With it, such a pair could be left
    undirected, or directed by the reservation, instead of directed the
    wrong way.
  - **A rename keeping the field number as one change** rather than a
    removal plus an addition.
  - **Equal element sets as "the same"** (`Equal`, an edge each way)
    rather than undirected. It matters for straddles and ties.

  Seriate-tuto's fourth point, whether a file added between two
  snapshots votes, is about combining files into a decision on two
  snapshots, so it's 0506 step 2's (N2), not this spec's.

## Questions answered by the user

1. **Should `advise`'s backward test take S1's definition?** Deferred,
   not in this spec (N3). `advise` already tests elements at the level
   of top-level definitions, has its own tests, and nothing measured
   says its test is wrong. To revisit once the comparator is measured in
   the sort.
2. **Should the window apply with this comparator?** The default stays
   30 days, and both are measured, with `--window 30` and
   `--window none` (S5).

## Test plan

Once S1 is written, in `git-seriate-fdp/tests/`:

1. One test per case of S1, on descriptors made by hand:
   - an added message, field, enum value, service or method directs the
     pair;
   - a removal directs it the other way;
   - an addition and a removal leave it undirected;
   - a field renamed, renumbered, retyped or relabeled leaves it
     undirected;
   - each ignored thing (an option, `json_name`, a comment, an
     extension, a oneof, `reserved`, a streaming flag) changed alone
     leaves it undirected: equal element sets;
   - nested messages and enums, and a map's entry message, are walked.
2. `the_comparator_is_symmetric`: on every pair of a set of
   descriptors, (a, b) is the mirror of (b, a).
3. `an_unparsable_version_is_incomparable_and_counted`.
4. `each_version_is_parsed_once_per_file`: the parse count equals the
   number of distinct versions within the window.
5. `settle_comparator_and_window`: the options, the record's lines, and
   a default run unchanged.

## Measured outcome

- **Implemented as specified:**
  - `git-seriate-fdp/src/elements.rs`, `ByElements`;
  - `seriation::Comparator` gains `name`, `end_file` and `unreadable`,
    all with defaults;
  - `Kit::comparators` lists the selectable ones;
  - `--comparator` and `--window` are on `settle` and `score`.
- **Tests:** `git-seriate-fdp/tests/elements.rs`, nine tests, pass:
  - each case of S1: additions of each kind both ways, an addition with
    a removal, each part of a field's identity, each ignored thing
    alone, nested messages, enums and map entries;
  - symmetry and never `Equal`;
  - an unreadable version counted once;
  - each version read once per file, and again after `end_file`;
  - the command line: an unknown comparator refused with the list, a
    bad window refused, the record's lines, `score` with the option.

  Every other test of `seriation`, `git-seriate` and `git-seriate-fdp`
  passes unchanged: the default comparator and window are as before.
- **Its cost on a real store** (seriate-tuto's R16, ten seeds,
  `settle --dry-run`, phase 3 alone after the dates, mean wall time per
  run):

  | comparator, window | half 1 (489 snapshots) | half 2 (897) |
  |---|---:|---:|
  | text, 30 days | 4.2 s | 31.4 s |
  | elements, 30 days | 3.7 s | 31.7 s |
  | elements, none | 41 s | 376 s |
  | text, none | 49 s | 416 s |

  The parse costs nothing measurable: one read per version per file is
  cheap next to the sort. With the window, the two comparators take the
  same time. Without it, the element comparator is about 10 % faster.
  Dropping the window is the cost: every pair of a file's instances is
  compared, about ten times the time. No version was unreadable. With
  neither option, the sort reproduces `a830e6d1`'s order
  (seriate-tuto's acceptance).
