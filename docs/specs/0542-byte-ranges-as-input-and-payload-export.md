<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0542 — `FILE@START..END` as input; protolens exports a field's payload, or its range

Status: implemented
Implemented in: 2026-12-06
App: prototext, protolens, prototools-complete
Refs: docs/specs/0480-fdp-scan-inflates-zip-and-gzip-members.md S6, S7
        (protoscan's `--origin`, `START..END`, the form read here);
        docs/specs/0114-protolens-range-type-override.md §1.1 (the payload
        range protolens already strips for messages);
        docs/specs/0123-protolens-batch-mode.md (protolens' batch `export`)

## Background

Agents decode blobs that sit inside larger files: an executable's data, an
archive member, a `bytes` field holding another blob. Today they cut them
out with `dd` or `tail -c | head -c` into a temporary file. This was the
step they repeated most by hand, and an off-by-one makes the decode fail or
mislead (reported by prototools, 2026-12-05). There are two cases:

1. `protoscan --origin` prints `NAME<TAB>START..END`. Nothing reads that
   form back.
2. `protolens B export --format binary PATH` strips the tag and length of a
   message only (`extract_binary`, `is_message`). A `bytes` field comes out
   with its tag and length, which the agent then strips by hand before,
   say, `zstd -dc`.

## Goals

- **G1.** Every command that reads a binary blob reads a byte range of a
  file, `FILE@START..END`, in protoscan's form.
- **G2.** One rule for offsets: those inside the blob are relative to the
  range, and the output gives the range once.
- **G3.** protolens exports a field's payload alone, or its absolute range,
  for G1 to read back without a temporary file.

## Non-goals

- **N1.** An open end (`FILE@START..`, "find where the record ends"). It
  is a separate spec: the end is a guess from the Scan policy, and that
  guess needs its own reporting. Here it is refused with a message saying
  so.
- **N2.** protoscan's `--inflate` origins (`gzip@…!0..1536`). Reading them
  means decompressing again in prototext and protolens. That comes later,
  with N1.
- **N3.** `encode`'s input. It is text, and a range in the middle of a
  text file has no use.
- **N4.** Absolute offsets inside the blob. They would mean passing the
  base through protolens' paths, annotations and messages, for nothing a
  reader can't add from G2's one line.

## Specification

- **S1. The form.** `FILE@START..END`, END exclusive. Each bound is decimal,
  or hexadecimal with `0x`/`0X` (disassemblers show hex). Output always
  prints decimal, as protoscan does. `START..` (N1) is refused: `open end:
  not supported yet`.
- **S2. One parser.** `prototools_complete::range` (the CLIs' shared
  plumbing) parses an argument into a path and an optional range. If the
  argument names an existing file as written, it is that file, whatever
  `@` it holds. Otherwise the last `@` splits path and range. When the
  part after it is not a range, the argument stays a plain path, so the
  error is the usual `input not found`. There is one exception, for a
  mistyped range: if that part contains `..` and the part before the `@`
  is an existing file, the error is `a.bin@50..9x: not a range: 50..9x`.
  A file is read only within its range (seek, then read), never whole.
- **S3. Checks.** If START > END, or END is past the end of the file, the
  run stops on that input with both numbers in the message: `a.bin@50..900:
  END 900 is past the end of the file (612 bytes)`. An empty range is
  allowed (an empty message).
- **S4. prototext.** `decode`, `score`, `list-schemas` and `is-canonical`
  accept the form for each positional input. `InputFile` gains the range,
  and the read sites in `run.rs` all call one `read_input(&InputFile)`
  instead of `fs::read(&f.abs)`.
  - A range applies to one file. With a directory or a glob, it is an
    error.
  - `-I` resolves FILE as before.
  - `--in-place` with a range is refused: it would replace the whole file
    with the decode of one range.
  - With `-O`, the output is named after the argument: `ROOT/a.bin@50..69`.
- **S5. What prototext prints.**
  - `decode` adds `# Range: FILE@START..END` to its text output in every
    form, `--no-annotations` included. When there is a `#@ prototext:`
    header, the line comes right after it, since that header must stay
    first for format detection. Otherwise it is the first line. Either way
    it comes before any `# Type:`/`# Score:` lines. It is a comment, so
    `encode` reads the output back as before, and protoc reads the
    `--no-annotations` form as before.
  - `list-schemas` and `score` give the range in `path:`, and
    `is-canonical` in its messages.
- **S6. protolens.** `BLOB` accepts the form, and `Blob::load` reads the
  range into its payload region. The title and the batch messages show
  `NAME@START..END`.
  - The companion script found beside the blob is `FILE@START..END.script`,
    so two ranges of one file never share one.
  - Every offset the TUI and `export` show stays relative to the range
    (G2).
- **S7. `export --format payload`.** A length-delimited node's value, or a
  group's contents, without tag, length or END_GROUP tag: the range that
  `message_payload_range` already computes. A node of another wire type is
  an error naming that wire type. `--format binary` is unchanged.
- **S8. `export --format range`.** Prints the same payload range as
  `FILE@START..END`. The offsets are absolute in FILE (the input range's
  START added), and FILE is as given on the command line. It composes:
  `prototext list-schemas "$(protolens B export --format range /2)"`.
  It is refused on a `#@ prototext` text blob: offsets in the encoded
  payload are not offsets in the file.

## Alternatives considered

- **`--offset`/`--length` options:** they apply to every input of a
  multi-file run, and protoscan's output can't be pasted into them.
- **Splitting at the first `@`:** a directory name may contain `@` (Nix
  store paths of some tools do). The last `@` plus the existence check
  covers both.
- **Absolute offsets throughout:** see N4.
- **Changing `--format binary` to strip any field's tag:** existing
  scripts rely on the message-only rule. A new format is explicit.

## Test plan

1. `range_parses` (prototools-complete) — decimal and hex bounds, a path
   with `@` that exists, the last `@` splitting, a non-range suffix staying
   a path, a mistyped range on an existing file named as one
   (`not a range`), an open end refused.
2. `range_checks` — START > END, and END past the end: each message names
   both numbers.
3. `decode_a_range` (prototext e2e) — a blob embedded between junk bytes:
   `decode FILE@S..E` equals decode of the cut-out file, plus the `# Range:`
   line, with and without `--no-annotations`; `encode` reads the annotated
   output back.
4. `origins_feed_prototext` (protoscan's CLI tests, prototext a
   dev-dependency already in the graph through fdp-scan) — two
   descriptors after noise: for each line `protoscan --origin` prints,
   prototext's command line given `FILE@<second column>` decodes what the
   cut-out bytes decode to. This ties the two forms together, so a change
   to either one breaks the test.
5. `list_schemas_a_range` — `path:` carries the range; a glob with a range
   is an error; `--in-place` with a range is refused.
6. `export_payload` (protolens) — a nested message of a ranged input:
   `--format payload` writes the value alone, the root's payload is the
   whole range, and a varint node is an error.
7. `export_range_round_trips` (protolens) — `--format range` gives the
   payload's place, absolute in the file; protolens reading that range
   back gives the same payload. `a_range_past_the_end_is_refused` covers
   S3 in protolens.

## Measured outcome

The tests above pass, as do the suites of prototools-complete,
prototext, protolens and protoscan.
