<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0561 — What the agents' guide lacked

Status: implemented
Implemented in: 2026-12-15
App: docs/manual, scripts/manual-examples.py
Refs: docs/specs/0559-recipes-and-pitfalls-for-agents.md (the recipes
        chapter and the pitfalls this extends),
        docs/specs/0556-the-manual.md (the runner and its fixtures; D5,
        fixtures never made by a tool the manual teaches)

## Background

After 0559, the downstream user whose agents work from a guide of their
own compared it with `agents.md` and `recipes.md`. They found nothing
wrong in ours, and listed what theirs has that ours lacks, in generic
terms: narrowing a refused guess, `findings` on a large message, going
from a disassembler to bytes, schemas embedded in a program, databases,
more pitfalls.

Each point was checked against our code before this spec:

- **Confirmed:**
  - `candidate_files`, a glob on defining files;
  - `findings`' `min_len` before scoring, `kind` after it, `field`,
    `max_nodes`, `collapsed` and `expand_unknown`;
  - protoscan's `~2` copies, and protoback's first-root rule with W7;
  - the `brotli@N` and `snappy@N` layers, read only where a place names
    them;
  - `show_type`'s `extensions`;
  - `PROTOTOOLS_DB`, read silently;
  - protolens' TUI when no subcommand is given.
- **Corrected:**
  - an origins index inside an `-I` root does no harm: protoback reads
    only descriptor suffixes (`.pb`, `.desc`, …);
  - `field` on an untyped node opens it one level only;
  - the server's `decode` has no raw mode (`prototext decode --raw`
    has).
- **Not ours to state as fact:** relocation forms (RELR, RELA) and
  sandbox mount points. They are the reader's environment, so they go in
  as cautions, not as claims about a given binary.

## Goals

- **G1.** Three recipes, each run by `manual-examples` on the fixtures:
  narrowing a refused guess further, `findings` on a message with
  unknown parts, and a program's own database against another.
- **G2.** Additions to recipes 1 and 2 (disassembler, embedded schemas)
  and to the pitfalls, where no fixture can show them.
- **G3.** One fixture: a program holding two differing copies of the
  same `.proto`, built with Python's standard library (0556 D5).

## Non-goals

- **N1. Brotli and Snappy examples.** Python's standard library writes
  neither, and no tool the manual teaches may make a fixture. The layers
  are named, with no example (`not-run.tsv` unchanged).
- **N2. An extension in the fixture schema.** It would change most
  outputs of the guide and the tutorials, for one sentence. The
  `extensions` field is described, not shown.
- **N3. A command that says which database the command line uses.**
  That would be a tool change, reported separately (D2).
- **N4. A protobuf-aware diff.** The pitfall says what to do instead.

## Specification

- **S1. The fixture** `twocopies` (`fixtures/build`): a file of bytes
  holding `shop/address.proto` from v2, then from v3, which differ.
  It is the same bytes at every build.
- **S2. Recipe 7: narrowing a refused guess further.**
  - Order: the program's own database first; then names near the blob;
    then `candidate_files` (a glob on defining files, which is what such
    names give); then `score_type` on the finalists.
  - Example: recipe 3's tie broken with `candidate_files:
    ["shop/address.proto"]`. Then `score_type` for two finalists on
    the Order's `ship_to`: the Address with no `unknown` and no
    `mismatches`, the Item `vetoed`.
- **S3. Recipe 8: `findings` on a message with unknown parts.**
  - A blob with an unknown field that holds a submessage: one finding
    with `collapsed`, then `field` set to its path (one level opened),
    then `expand_unknown`.
  - In the text: `min_len` skips nodes before scoring, so the budget
    goes to larger ones; `kind: "mismatch"` filters the list after
    every node is scored; `field` with `max_nodes` bounds a sweep.
- **S4. Recipe 9: a program's database against another.**
  - `score_type` of the Order with the v1 database, then with v3, both
    from a catalog. The fields known only to v3 come out as `unknown`.
  - In the text: an unknown field may be a gap in the database (a file
    left out, a newer version), not bad bytes.
  - `show_type` lists a type's extensions with number and defining file.
  - A program's own database knows only the extensions it links.
- **S5. Recipe 2, completed:**
  - **The `twocopies` example:** protoscan writes `order.pb` and
    `order~2.pb` (`address.proto` is the same in v2 and v3, so written
    once); protoback keeps the first file it reads and warns W7, within
    one root too. Moving a copy to a directory given first chooses it.
  - **No magic number:** `FILE@brotli@N` and `FILE@snappy@N` read
    brotli and raw Snappy where the offset is known; `inflate` can't
    find them.
  - **A descriptor package of its own:** an organization may compile
    `descriptor.proto` under another package, and then its descriptors
    decode as that package's `FileDescriptorProto`.
- **S6. Recipe 1, completed (text, no example):**
  - take the length from the code that uses the blob;
  - a table of embedded files may store a NUL byte after the data that
    its size doesn't count;
  - convert a table of pointers in one `ranges` call;
  - a pointer read from the file may not be the address the program
    uses (relocations aren't applied): read it as the disassembler shows
    it;
  - dump bytes that aren't in the file (`.bss`, built at load time)
    from the disassembler to a file under the root first;
  - a disassembler in a sandbox may name the same file by another path
    than the server.
- **S7. The pitfalls in `agents.md`**, added:
  - the command line takes its database from `PROTOTOOLS_DB` (or an
    older name) without saying so, and a shell that sets another one
    wins; the server's `about` says which one it uses;
  - when a raw decode (`prototext decode --raw`) and a typed one
    disagree, the raw one shows the bytes: recheck the type;
  - no tool diffs two messages field by field: decode both to text and
    diff that (reordered repeated fields show as changes), or compare by
    key in a script; two snapshots' schemas diff with `git diff` in a
    store;
  - protolens with no subcommand opens an interactive viewer; an agent
    uses its subcommands or the server;
  - a script that aggregates many messages reads the decoded fields
    from the Python binding (`prototext_codec_lib.decode_fields`) rather
    than parsing text (D1, option b);
  - a closing pointer to the traps each recipe covers.

## Decisions

- **D1. The Python binding** (`prototext_codec_lib.decode_fields`), for
  scripts that aggregate a repeated field. Options:
  - (a) leave it out of the agents' guide, as the guide covers the
    command line and the server;
  - (b) one pitfall that points to it;
  - (c) a reference page of its own.

  Decided: (b). (c) belongs to a spec on the binding, which no page
  documents today.
- **D2. Saying which database the command line uses** (N3) is reported
  to our user as a possible tool change, not specced here.
- **D3. Recipes over pitfalls.** Where a fixture can show a point, it
  becomes a recipe with output checked by the runner. Otherwise it goes
  in as a sentence, never as an example that isn't run.

## Test plan

1. `manual-examples` runs recipes 7 to 9 and recipe 2's new example,
   and compares their output (in `ci`).
2. The fixtures' build gives the same `twocopies` twice (SHA-256
   compared at implementation).
3. Every claim in S5 to S7 that names an option or a field is checked
   against the code at implementation, as this spec's Background did.
4. `scripts/manual-links.py`, run in `ci` as `manual-links`: every
   relative link between the manual's pages names a file that exists,
   and every `#anchor` a heading of it, as GitHub makes anchors. Python
   alone, so a broken link fails before any tool is built.

## Measured outcome

- `manual-examples` passes on every chapter, recipes 7 to 9 and
  recipe 2's new examples included.
- The fixtures' build, run twice, gives the same `twocopies` (SHA-256
  compared).
- Every option and field the new text names was checked against the
  code and the commands' help: `candidate_files`, `--candidate-files`,
  `min_len`, `kind`, `field`, `max_nodes`, `collapsed`,
  `expand_unknown`, `unknown`, `mismatches`, `vetoed`, W7's wording,
  `brotli@N`, `snappy@N`, `PROTOTOOLS_DB`, `decode --raw`,
  `decode_fields`, protolens' subcommands.
- `field` on an untyped node opens one level, as the recipe shows:
  under it, `9/3` is reported with its own `collapsed`.
- `manual-links`: 39 links, none broken; on a copy with a missing file
  and a missing heading, both reported, exit 1.
