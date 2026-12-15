<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# Concepts

The ideas the tools share, each with the words the command lines and
the server use for it. The [glossary](glossary.md) lists every spelling.

## Descriptors

A program built from `.proto` files usually keeps them, compiled, as
*descriptors*: one `FileDescriptorProto` per file, itself a protobuf
message, which names the file, its package, its imports and every
message, enum and field it declares. The program uses them at run time,
to print a message as text or to check its fields; we use them to get
the schema back.

- **protoscan** finds descriptors in any file: a program, a library, an
  archive. With `--inflate` it looks inside zip, gzip and zstd members,
  Java class files and Python modules too.
- **protoback** turns descriptors back into `.proto` files.

## Databases and the scoring graph

A *database* is a set of descriptors made for decoding: protoback writes
one with `--db-out DIR`, holding

- `db.desc`, the descriptors;
- `hopcroft.rkyv`, the *scoring graph*: every type compiled into one
  graph, which scores a message's bytes against all types at once;
- `index.rkyv`, an index of the types, so that a large database loads
  only what a call needs;
- `proto/`, the `.proto` files.

A database without its scoring graph decodes a message as a type it is
told, but can't guess one. With no database at all, prototext and
protolens know the well-known types (`google.protobuf.*`), and
`decode --raw` shows field numbers and wire types alone.

Every tool takes `-d, --db` (the server: `db`): a database directory, a
descriptor set file, or a name from the *catalog*, a TOML file
(`PROTOTOOLS_CATALOG`) that names the databases an operator has.

## Types and verdicts

A message's bytes don't name their type. Scoring them against a type
counts what fits (a field the type declares, with the right wire type)
and what doesn't (an unknown field, a value out of range, a wrong
encoding); the best score wins.

The *verdict* says how sure the guess is:

- **clear**: one type has the best score, and the score is at least the
  threshold (`--min-score`, 0 by default);
- **ambiguous**: several types share the best score;
- **none**: no type reaches the threshold.

A tool decodes only on a clear verdict, unless told the type
(`--type`). Otherwise it says why, and decodes nothing.

## Places

Every tool that reads bytes takes them where they are, as a *place*:

- `FILE`: the whole file;
- `FILE@START..END`: bytes `START` to `END` (exclusive), in decimal or
  `0x` hexadecimal;
- `FILE@ORIGIN`: inside a member of the file, as protoscan's `--origin`
  prints it, such as `app.jar@zip@7340032!assets/api.binpb!88..4210`
  (in the zip member at offset 7340032, named `assets/api.binpb`, bytes
  88 to 4210), or `firmware.bin@gzip@16!0..1536`. The layers are `zip`,
  `gzip`, `zstd`, `brotli`, `snappy`, `class` (a Java class file's
  strings) and `py` (a Python module's string literals, where protoc's
  `_pb2.py` keeps each descriptor).

What one tool prints as a place, the next takes as its input: protoscan
finds a descriptor, prototext decodes it, and the server's `decode`
gives each `bytes` field's payload as a place for another call.

## Stores, snapshots and histories

git-seriate keeps versions of files whose order is unknown, and orders
them. The files of one build are a *snapshot*; a *store* is a git
repository holding snapshots.

- **Identity**: a snapshot's name, unique in its store (`--id`).
- **Build time**: when its build was made, in seconds since the epoch;
  the first evidence of its order, not the last.
- **Settle**: sort the snapshots, and write them as a *history*: a git
  branch per lineage, one commit per snapshot, oldest first, so that git
  shows how each file changed. `--into NAME` names the history.
- **Lineage**: the snapshots of one line of builds (a product's branch,
  a vendor's fork), settled as its own branch, `HISTORY/LINEAGE`. A
  snapshot is in `default` until a statement (`lineage set`) puts it in
  another.
- **Roots**: the newest version of every file a history holds, written
  out as a directory for protoback's `-I`.
- **Dry run**: every command that changes a store says what it would do
  with `--dry-run`, and writes nothing.

git seriate-fdp is git-seriate for descriptors: its snapshots hold the
descriptors of a program (`extract`), compared field by field when
sorting, and rendered as text in the history so that a diff reads.

## The server

prototools-mcp answers the same questions for an agent, over the Model
Context Protocol. The operator starts it, through the agent's client,
with:

- **roots** (`--root`): the directories a call may read; every path a
  call gives is resolved against the first, and must lie under one of
  them once its symbolic links are followed;
- a **database** (`--db`) or a **catalog** (`--catalog`); a call may
  name another (`db`), and `use_db` sets the session's;
- **deadlines**: `--deadline` for a call, `--long-deadline` for the long
  tools (`scan`, `hints`, the store tools), which run beside the others;
- `--stores`, to offer the store tools: the reading commands of git
  seriate-fdp, and the others as dry runs. The server writes nothing.
