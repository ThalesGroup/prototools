<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0508 — hints read the Go descriptor variables

Status: implemented
Implemented in: 2026-11-29
App: git-seriate-fdp
Refs: docs/specs/0492-extraction-hints-what-an-executable-tells-beyond-its-descriptors.md
        (the hints this extends: S2's Go hints, from `pclntab`; S3's C++
        hints, a byte search of NUL-separated strings; S4, experimental),
        docs/specs/0494-extract-records-the-evidence.md (S1: the
        registrant, which will read this field; not implemented yet),
        docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (S2 step 1: a copy placed by its registrant, never `go_package`);
      seriate-tuto `docs/specs/0008-lineage-policies.md` (S13 and S15:
        the counts below; `analysis/0008/descriptor_vars.py`,
        `analysis/0008/descriptor_symbols.py`)

## Background

0492's Go hints name the package that registers each *clear* copy
(protobuf-go's registry): its `proto_init` is a function, and
`pclntab`, which survives stripping, lists every function. For the
*gzip* copies (golang/protobuf v1, gogo) they name almost none. On
seriate-tuto's bench, the gzip copies are a quarter of all copies, and
53,916 of their 60,572 have no package named.

Those generators register a file from a package-level variable,
`<package>.fileDescriptor_<hash>`. A variable isn't in `pclntab`. Its
name is only in the symbol table's strings (`.strtab`), which
`go build -ldflags=-s` and `strip` remove.

Measured in seriate-tuto, over the 1,118 executables holding gzip
copies, each searched for `.fileDescriptor` (0008 S15):

| the suffix after `fileDescriptor` | occurrences | executables | what it tells |
|---|---:|---:|---|
| `_` and 16 hex digits | 10,425 | 210 | pairs a gzip copy exactly: the first 8 bytes of SHA-256 of the file's name. Every one paired, and none disagreed with seriate-tuto's placement |
| `_<name>_` and 16 hex digits | 440 | 128 | a package and a stem. Its hash is neither the file's name's nor the descriptor's, and pairs nothing found |
| digits only (`0`) | 74 | 37 | a package only, and on the bench never a package holding a gzip copy |
| a name, a letter first | 2,029 | 897 | mostly other code's names (`fileDescriptors`, `Plugin`, …): 6 of 1,234 match a copy's stem |

- **Where a symbol ends:** a match followed by NUL is a string-table
  entry, 12,173 of them. The 795 others are longer symbols that contain
  the string (`…procfs.Proc.fileDescriptors.…`).
- **The package:** always shaped as a Go import path, 1,530 of them with
  `/vendor/`.
- **Reach:** the hashed form covers 92.6 % of the gzip copies in the 210
  executables that kept their symbols. That is 17.2 % of the bench's
  gzip copies, because published release builds are mostly stripped.
  Unstripped builds (debug builds, internal tools, `go build` without
  `-s`) keep it.

## Goals

- **G1.** 0492's Go hints report the descriptor variables an executable's
  bytes name, so that a reader (and later 0494's registrant) can give a
  gzip copy its registering package, as `proto_init` does for a clear
  one.
- **G2.** Cheap, as 0492 G2: a byte search, no symbol-table parsing, no
  disassembly, nothing run.
- **G3.** What the bytes say, raw: each variable's package and suffix as
  found. Pairing a variable with a copy is the reader's.

## Non-goals

- **N1. Pairing in `hints`.** `hints` doesn't know the executable's
  copies. Pairing by the name's hash belongs to whoever holds the copies:
  0494's registrant when it is implemented (seriate-tuto's "C"), or a
  script.
- **N2. Name-shaped suffixes** (a letter first): on the bench they are
  other code's names almost always (6 of 1,234 match a copy's stem).
  Reporting them would put noise in a field meant to be exact.
- **N3. Reading `.symtab` properly** (ELF, Mach-O, PE symbol tables):
  the NUL-terminated string is what identifies a symbol here, as for
  the C++ hints, and a byte search finds it in any of the three formats.
- **N4. Normalizing the package:** `/vendor/` paths and `%2e` are
  reported as 0492 reports `proto_init`'s packages, with `%2e` read as
  `.`. Resolving a package to a module is the reader's, by the build
  info.

## Specification

- **S1. `descriptor_vars`,** a new field of the `go` hints, beside
  `proto_init`: a list of `[package, suffix]`, sorted and deduplicated.
  It is present, and possibly empty, whenever `go` is.
- **S2. What is read:** the **whole file**, not only `pclntab`'s tables.
  The variables are in the symbol table's strings, which aren't
  `pclntab`'s, and from format 1.16 on 0492 reads only those tables. The
  file is split at NUL bytes, as the C++ hints split it; the piece after
  the last NUL, which no NUL ends, is not read. A piece is kept when it
  reads `<package>.fileDescriptor<suffix>`:
  - the package and the rest split as 0492 splits a Go symbol
    (`split_symbol`: at the first `.` after the last `/`, `%2e` read as
    `.`), the rest beginning with `fileDescriptor`;
  - the package non-empty;
  - the suffix one of three shapes, the only ones kept:
    - `_` and exactly 16 lowercase hex digits (the hashed form);
    - `_`, a name of letters, digits and `_`, then `_` and 16 lowercase
      hex digits (the named and hashed form);
    - one or more digits (the numbered form).

  A piece with anything else after the suffix (a longer symbol, a
  method, a nested function) doesn't match a whole piece, and is not
  kept. On seriate-tuto's bench the three shapes are 10,939 of the
  12,173 NUL-terminated matches; no kept match has a `.` in its
  package's last element, and no hex digit is uppercase. The 917 matches
  whose package would hold a `.` are methods (`…/procfs.Proc.fileDescriptors`),
  which the shapes exclude.
- **S3. What each form tells a reader,** in `hints`' help and in 0492's
  spec:
  - **hashed:** the copy whose file name's SHA-256 begins with these 8
    bytes is registered by this package. On seriate-tuto's bench, every
    one paired a gzip copy this way;
  - **named and hashed:** a package and a stem. Its hash is neither the
    file's name's nor the descriptor's; on the bench it paired none;
  - **numbered:** a package only. On the bench it paired none.
- **S4. Experimental,** as 0492 S4: the field may change with the
  rest of the hints' output.

## Alternatives considered

- **Every `fileDescriptor…` symbol, raw** (seriate-tuto's first
  proposal). The verification showed the name-shaped ones are other
  code's (N2); the three kept shapes are those a generator emits.
- **Pairing in `hints` itself,** by running fdp-scan's copies through
  the hash. That would make `hints` a second extractor; N1 keeps it a
  reader of the bytes.
- **Reading only `pclntab`'s regions,** as the other Go hints do: the
  variables aren't there (S2).

## Test plan

On bytes made by hand (a `pclntab` header, as 0492's tests make it,
then string-table pieces):

1. `descriptor_vars_reads_the_three_forms`: `a/b.fileDescriptor_0123456789abcdef`,
   `a/b.fileDescriptor_grpc_broker_0123456789abcdef` and
   `c.fileDescriptor0`, each NUL-terminated, give the three entries, in
   order.
2. `descriptor_vars_skips_other_names`: `p.fileDescriptors`,
   `p.fileDescriptorPlugin`, `p.Proc.fileDescriptors.func1`,
   `p.fileDescriptor_0123` (too short) and `p.fileDescriptor_0123456789ABCDEF`
   (uppercase) are not kept.
3. `descriptor_vars_reads_the_whole_file`: a variable outside the
   `pclntab` tables, in a 1.20 layout, is found.
4. `descriptor_vars_reads_packages_as_proto_init_does`: a `/vendor/`
   package is kept as is, and `%2e` is read as `.`.
5. `descriptor_vars_is_empty_not_absent`: a Go executable with none
   gives `[]`.
6. `descriptor_vars_skips_methods`: `p/q.Proc.fileDescriptors` and
   `p/q.(*Proc).fileDescriptors`, each NUL-terminated, are not kept, so
   no package is read with a type in it.
7. `descriptor_vars_skips_longer_symbols`: `p.fileDescriptor_0123456789abcdef`
   followed by `.func1` or by the byte 0xc2 before its NUL is not kept.
8. `descriptor_vars_needs_a_nul`: a match at the very end of the file,
   with no NUL after it, is not kept, and nothing is read past the end.
9. On a real executable: seriate-tuto's counts reproduced by
   `git seriate-fdp hints` on its bench, over the 1,118 executables
   holding gzip copies (10,425 hashed in 210 executables, 440 named and
   hashed, 74 numbered), run by seriate-tuto.

## Measured outcome

- **Tests 1 to 8 pass,** on bytes made by hand
  (`git-seriate-fdp/src/hints.rs`). Two cases the plan didn't name are
  covered with them: an empty package (`.fileDescriptor_…`) and an empty
  name (`fileDescriptor__<16 hex>`) are not kept.
- **Test 9 passes** (seriate-tuto 0008 S22, 2026-11-30): `hints` at
  `66c84526`, on the 1,118 executables of seriate-tuto's bench holding
  gzip copies, reports 10,425 hashed in 210 executables, 440 named and
  hashed in 128, 74 numbered in 37: exactly seriate-tuto's counts. Per
  executable, the `[package, suffix]` set equals its byte search's for
  1,118 of 1,118.
- **The whole file is now split at NUL twice,** once for the C++ hints
  and once for these. Both are a linear scan; merging them was not worth
  coupling the two readers.
