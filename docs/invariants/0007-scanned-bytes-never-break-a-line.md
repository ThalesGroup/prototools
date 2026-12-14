<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0007 — scanned bytes never break a line

Spec: docs/specs/0560-scanned-bytes-never-break-a-line.md

## The guarantee

- Every byte that protoscan, fdp-scan or `git seriate-fdp` prints from
  a scanned file (a member's name, a descriptor's name, an input's
  label in an origin) is printable ASCII: other bytes, and `%`, `!`
  and `;`, are percent-encoded.
- A place reads back to the exact bytes of the names it holds.

## Why it matters

Their reports are read one line per event (`skipped PLACE: REASON`,
`NAME\tPLACE`). A scanned file is untrusted: a name it holds may carry a
line break, a tab or bytes that aren't UTF-8. Printed as it is, it
splits a line or shifts a column, and a reader drops or misreads the
event, descriptors included.

## Regression tests

- `prototools-members/src/lib.rs`, `names_escape_to_one_printable_line`.
- `protoscan/tests/cli.rs`, `scanned_bytes_never_break_a_line`.
