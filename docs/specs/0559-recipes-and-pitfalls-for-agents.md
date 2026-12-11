<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0559 — Recipes and pitfalls for agents

Status: implemented
Implemented in: 2026-12-11
App: docs/manual, scripts/manual-examples.py
Refs: docs/specs/0556-the-manual.md (the manual, its runner and
        fixtures; this reverses its N2, "how-to recipes", for agents),
        docs/specs/0547-mcp-after-run-4-paths-filters-batches.md
        (`address_range`'s `ranges`)

## Background

`docs/manual/agents.md` (0556) says which tool answers which question,
what a whole, partial or refused answer looks like, and in which order
calls chain. It shows no worked sequence of calls, and it names no trap.
A downstream user's agents work from a guide of their own that has both.
They asked for its generic part to come from us (their request, section
3):
- recipes for scanning, building a binary's own database, guessing,
  decoding by field, findings, and origins through compressed members;
- going from a disassembler's address to the file's bytes;
- the pitfalls.

Two of these can't be shown on the manual's fixtures today. The fixture
program is not a real ELF file, so `address_range` is listed in
`not-run.tsv`. No fixture has a compressed member.

## Goals

- **G1.** A chapter of recipes, `docs/manual/recipes.md`. Each recipe is
  a question, then the calls that answer it, then what to read in each
  result. Each runs in `manual-examples` like every other example.
- **G2.** A "Pitfalls" section in `agents.md`: each trap with what it
  looks like in a result and what to do instead. Where the fixtures can
  show the trap, a recipe shows it.
- **G3.** Fixtures for the two missing recipes: a real ELF file and a
  zip, built from the text fixtures with Python's standard library, never
  with a tool the manual teaches (0556 D5). `address_range` leaves
  `not-run.tsv`.

## Non-goals

- **N1. Client setup:** spec 0558.
- **N2. The command line's equivalent of every call.** Each recipe names
  the command that does the same, and links its reference page. The
  tutorials teach the command lines.
- **N3. Taking the downstream's guide.** Ours is written from our tools
  and checked against them. Their text would bring their paths and
  internal parts, and would need the same checking. They may send what
  ours lacks.

## Specification

- **S1. The fixtures** (`docs/manual/fixtures/build`), both the same
  bytes at every build:
  - `service`: a 64-bit ELF executable with one loadable segment at
    0x400000 and a `.rodata` section holding the Order at 0x400100;
  - `app.jar`: a zip holding `assets/schema.pb` (the v3 descriptor
    set, deflated) and `assets/order.binpb` (stored), with dated
    members.
- **S2. The recipes:**
  1. from a disassembler's address to a message: `address_range`, then
     `guess_type` and `decode` on the range; many addresses at once with
     `ranges`, a failing one reported in its place;
  2. the schemas in a compressed member: `scan` with `inflate`, then
     `decode` a place as `google.protobuf.FileDescriptorProto`; the
     operator builds the program's own database with `protoscan
     --inflate` and protoback;
  3. a refused guess: an `ambiguous` verdict, then `candidates`, or a
     `type`;
  4. one field and what it holds: `decode` with `field`, then the
     payload's place given back to `guess_type`;
  5. the rest of a long answer: `truncated`, then the same call with
     the `cursor`;
  6. how much a verdict is worth: a 2-byte blob guessed `clear` with a
     score of 1, set against the Order's 13.
- **S3. The pitfalls** in `agents.md`:
  - a short blob fits many types, so read `matched` against `len`;
  - `none` means no type in this database, not "not protobuf", so build
    the program's own database (recipe 2);
  - `address_range` gives the file's bytes, not memory: relocations
    aren't applied, and `.bss` has no bytes in the file;
  - a database without its scoring graph decodes but doesn't guess;
  - every result names its database, and a restarted server forgets
    `use_db`: check `database` before comparing two answers;
  - paths are relative to the first root, and a place a result gives is
    passed back as it is;
  - a cut result says so (`truncated`, `omitted`, `cut`), and `findings`
    stops before the deadline with a cursor.
- **S4.** `README.md`'s map and `agents.md` link the chapter.

## Test plan

1. `manual-examples` runs every recipe and compares its output (in
   `ci`). Its smoke test now finds `address_range` called.
2. The fixtures' build is run twice in a row and gives the same bytes:
   checked by hand at implementation (`service`, `app.jar`).

## Measured outcome

- `manual-examples` passes on every chapter, the recipes included, and
  its smoke test finds `address_range` called.
- The fixtures' build, run twice, gives the same `service` and `app.jar`
  (SHA-256 compared). readelf reads `service` as an x86-64 executable
  with its `LOAD` segment and `.rodata`.
- A cursor's key covers the blob, `type`, `field`, `max_depth` and `db`,
  not `max_fields` (`engine.rs`, `call_key`): recipe 5 says so.
- Not checked: the examples in the Nix sandbox (`nix-build -A
  manual-examples`), which `scripts/check --nix` runs before a push.
