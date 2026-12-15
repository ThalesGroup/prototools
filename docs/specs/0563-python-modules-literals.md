<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0563 — The descriptors in Python modules' literals

Status: implemented
Implemented in: 2026-12-15
App: prototools-members, fdp-scan, protoscan, git-seriate-fdp, prototools-mcp
Refs: docs/specs/0481-fdp-scan-reads-java-class-files.md (the layer this
        one is built like: a member read as parts decoded from it),
        docs/specs/0480-fdp-scan-inflates-zip-and-gzip-members.md (places;
        S6, the layers' text),
        docs/specs/0560-scanned-bytes-never-break-a-line.md (what is
        printed from a scanned file)

## Background

protoc's Python output keeps each `.proto` file's compiled schema in the
generated `_pb2.py`, as a string literal holding the serialized
`FileDescriptorProto`:
- `AddSerializedFile(b'...')`, since protobuf 3.20;
- `serialized_pb=b'...'`, or `serialized_pb=_b('...')` (a text literal
  encoded as Latin-1), before.

The literal is escaped (`\x0c`, `\n`, `\"`), so the descriptor's bytes are
nowhere in the file: a scan that looks for descriptor bytes finds none. A
downstream user's held-out run found 38 of 53 Python wheels with no
descriptor in any binary member; their schemas are in `_pb2.py` text.

## Goals

- **G1.** `--inflate` reads a Python module in an archive for its string
  literals, and finds the descriptors they hold, as it does for a Java
  class file's strings.
- **G2.** Nothing is run: a lexer of string literals, no parser, no
  evaluation.
- **G3.** A descriptor found there is told from a compiled one by its
  place: a `py` layer.

## Non-goals

- **N1. A lone `.py` file, or a tarball's.** The walk sees an archive
  member's name; a module given as the input, or inside a tar (which the
  walk doesn't read), is scanned as bytes, as before.
- **N2. Other languages' generated sources** (Ruby, C#, PHP, Go). Each
  would be a lexer of its own, behind the same kind of layer.
- **N3. Running or importing anything,** to get a descriptor a literal
  doesn't hold whole.

## Specification

- **S1. Which members:** a zip member whose name ends in `.py`. It is read
  as a Python module, never scanned raw (its text holds no descriptor
  bytes). One that isn't UTF-8 text, or holds a string that doesn't end,
  is skipped, `python-file`.
- **S2. The lexer** (`prototools_members::python`): the module's string
  literals in source order, each decoded to the bytes it stands for:
  - prefixes `b`, `r`, `u`, `f` and their pairs; single, double and
    triple quotes;
  - adjacent literals joined, across whitespace, line continuations and
    comments, as Python joins them;
  - escapes undone: `\\`, `\'`, `\"`, `\a` to `\v`, octal, `\xhh`, a
    backslash before a newline; an unknown escape keeps its backslash;
    in a text literal, `\uXXXX` and `\UXXXXXXXX`;
  - a text literal's value as Latin-1 (what `_b()` encoded it as); one
    with a character past U+00FF, an f-string, or `\N{...}`, gives no
    value;
  - comments skipped, and names skipped whole, so that a name's last
    letters aren't taken for a prefix.
- **S3. What is kept:** the literals' values, joined, are scanned under the
  layer `py`; a descriptor counts only when it is one literal's whole
  value, as protoc writes it. One that isn't is reported cut, as for a
  class file. This is the class file's walk (0481 S3), shared: only the
  layer and the rule for whole parts differ.
- **S4. Places:** the layer is written `py`, with no offset, after the
  member it decodes: `wheel.whl@zip@N!google/api/http_pb2.py!py!0..290`.
  A place reads back: the member, its literals joined, the range.
- **S5. What is printed:**
  - `protoscan`'s closing line adds `, python N` after `class N`, only
    when some module was read: for every input with none, the line is
    as it was (`agents.md` promises it until 1.0);
  - the server's `scan` result gains `python` among its `members`;
  - the help of `--inflate` (protoscan, git seriate-fdp, the server's
    `scan`) and of every place argument names the layer.
- **S6. git seriate-fdp:** `extract --inflate` reads wheels' modules too,
  so a snapshot of a wheel extracted with `--inflate` holds more
  descriptors than before. As `--inflate` itself, a choice to make once
  for a history.

## Decisions

- **D1. By the member's name,** rather than by recognizing Python text
  in any buffer: a `.py` member is the case the need names, and any text
  buffer would put JSON, YAML and source files of other languages
  through a lexer they don't match.
- **D2. A descriptor is a whole literal,** rather than any range of the
  joined values: protoc writes one literal per file, and a range across
  two literals would be an accident of joining.
- **D3. One walk for class files and Python modules,** rather than a copy.

## Test plan

1. `prototools_members::python`'s unit tests: both protoc forms, the
   escapes and joins, names that end like a prefix, triple quotes, what
   isn't Python.
2. `fdp-scan/tests/inflate.rs`, `python_modules`: in one zip, two
   modules protoc wrote (`tests/python/`, made with libprotoc 36.2) and
   one in the older `_b()` form, written by the test: three descriptors,
   each through `py` and reading back to its file's name; a `.py` that
   isn't Python skipped; the counts.
3. protoscan's tests: the closing line unchanged for inputs with no
   module.
4. The manual's examples: `scan`'s `members` with `python`.
5. At implementation, on two public wheels: the SHA-256 of every
   descriptor protoscan finds, against a list made by another tool (a
   Python `ast` reader that runs nothing).

## Measured outcome

- `googleapis-common-protos` 1.52.0 (`serialized_pb=b'...'`) and 1.76.0
  (`AddSerializedFile`), downloaded from PyPI and matching the wheel
  SHA-256 the list gives: `protoscan --inflate` finds 48 and 63
  descriptors, every one through `py`, and their SHA-256 sets equal the
  list's exactly, none missing, none extra.
- The tests of the plan pass, with every test of the crates touched.
