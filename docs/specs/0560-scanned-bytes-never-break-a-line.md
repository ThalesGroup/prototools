<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0560 — Scanned bytes never break a line

Status: implemented
Implemented in: 2026-12-14
App: prototools-members, fdp-scan, protoscan, git-seriate-fdp
Refs: docs/specs/0480-fdp-scan-inflates-zip-and-gzip-members.md (S6, places and their
        escapes; S8, the origins a record joins),
        docs/specs/0481-fdp-scan-reads-java-class-files.md (S3, a cut descriptor's
        name)

## Background

A 2.0 GB executable held the bytes `PK\x03\x04` by chance. protoscan
read the 26 bytes after them as a zip local header with compression
method 44043, skipped it, and printed:

    skipped zip@642932454!\x01\xEF\xBF\xBD\n\x11: method 44043

The "name" was the header's garbage, printed as it was: its `0x0A` cut
the line in two, and a downstream parser reading one `skipped PLACE:
REASON` per line dropped the whole archive, its 2 descriptors included.

Two defects:
- a place escaped only `%`, `!` and `;` (0480 S6); every other byte of
  a scanned file's name went out as it was, and a name that wasn't UTF-8
  was decoded lossily, so the place couldn't read back to it;
- a header naming a compression method the zip format doesn't define
  was taken for a member.

## Goals

- **G1.** Whatever a scanned file holds, a line that protoscan or
  `git seriate-fdp` prints is one event, in printable ASCII.
- **G2.** A place reads back to the member name's exact bytes.
- **G3.** Bytes that only start like a zip header are not a member.

## Non-goals

- **N1.** The index `protoscan -O` writes keeps its own escapes (`\t`,
  `\n`, `\\`), which already hold one descriptor per line.
- **N2.** The server's output is JSON, whose strings already escape
  every control character.

## Specification

- **S1. One escape, RFC 3986's percent-encoding** (the `percent-encoding`
  crate, already in the lock): every byte outside printable ASCII
  (controls, DEL, ≥ 0x80), and `%`, `!`, `;`, as `%XX`, uppercase. It is
  `prototools_members::escape`, used for:
  - a zip member's name in a place;
  - an input's label prefixing a group's origins (`git seriate-fdp`);
  - a cut descriptor's name (`cut NAME`, 0481 S3);
  - the descriptor names protoscan lists, and the name its collision
    error gives.

  A UTF-8 name with letters beyond ASCII is now written encoded:
  `é.pb` is `%C3%A9.pb`.
- **S2. Reading back:** every `%XX` decodes, whichever byte it gives; a
  `%` not followed by two hexadecimal digits is refused. A place written
  before this spec reads back as it did.
- **S3. Names are bytes:** `MemberKind::Zip`'s `name`, `ZipHeader`'s and
  `SkipReason::Cut`'s are `Vec<u8>`, as the file holds them.
- **S4. A zip header names a defined method** (APPNOTE 6.3.10, 4.4.5: 0
  to 20, 93 to 99), else it isn't one. Its bytes stay the enclosing
  buffer's, scanned in the clear, and nothing is reported. A defined
  method that isn't read (bzip2, 12) is still skipped as `method 12`.

## Decisions

- **D1. Percent-encoding over backslash escapes.** A place already used
  `%XX` for its three separators; widening the same scheme keeps old
  places readable (S2), and the standard crate decides what is encoded.
  Backslash escapes would have made two schemes inside one place.
- **D2. Encoding UTF-8 beyond ASCII** rather than keeping it: printable
  ASCII is the only output no terminal, locale or parser misreads, and
  the crate offers no other set. Member names beyond ASCII are rare in
  the archives scanned.
- **D3. An undefined method makes no header** rather than a skip with
  no name: such bytes are no member, so a member count that includes
  them would be wrong too.

## Test plan

- `prototools-members`, `names_escape_to_one_printable_line`
  (invariant 0007): a name with a control byte, a line break, a tab,
  invalid UTF-8, DEL and the three separators gives printable ASCII and
  reads back to its bytes.
- `prototools-members`, `an_undefined_method_is_no_zip_header`.
- `protoscan/tests/cli.rs`, `scanned_bytes_never_break_a_line`
  (invariant 0007): a false header with method 44043 and a garbage name
  prints nothing; an encrypted member named `a\nb\xFF.pb` prints one
  line, `skipped zip@N!a%0Ab%FF.pb: encrypted`.

## Measured outcome

- The tests above pass, and every test of the crates touched.
- protoscan refuses a descriptor whose name holds a control byte or `%`
  before printing it, so escaping the listed names changes no output
  seen so far; it stays as a guard.
