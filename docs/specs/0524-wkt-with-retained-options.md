<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0524 — the WKT schema database built with source-retention options kept

Status: implemented
Implemented in: 2026-12-03
App: nix (`wkt-rkyv`), prototext's prebuilt WKT
Refs: docs/specs/0067-wkt-db.md (the built-in WKT schema database);
      docs/specs/0521-extension-range-declarations-rendered.md (declarations
        rendered when the descriptor holds them)

## Background

`wkt-rkyv` compiles the well-known types with `protoc` and hands the set to
protoback, which writes the scoring graph (`wkt.rkyv`), the lazy index
(`wkt_index.rkyv`), the schema database and the decompiled `.proto` copies.
Those copies serve two uses: automatic type inference (the graph), and the
corpus users browse, in an editor, to understand binary protobufs.

`protoc` ran with its default, stripping source-retention options; no spec
chose it (0067 does not mention retention). The browsable `descriptor.proto`
then lacked the 12 extension declarations of the official source (protobuf
36.2's `include/google/protobuf/descriptor.proto`), which say which extension
numbers are taken and by what (`FeatureSet`'s `.pb.cpp`, `.pb.java`, …).
What generated code embeds is stripped (Python's `descriptor_pb2` carries
none of the declared names); the official `.proto` is not.

## Goals

- **G1.** The decompiled WKT copies are the official sources: what
  `--retain_options` keeps is rendered.
- **G2.** Type inference unchanged: the scoring graph identical.

## Non-goals

- **N1.** A descriptor found in a binary: rendered as found, stripped; this
  concerns only the built-in reference copies.

## Specification

- **S1.** `wkt-rkyv` compiles the well-known types with `--retain_options`.
- **S2.** `prototext/wkt/prebuilt/` refreshed (`wkt-prebuilt-check`).

## Alternatives considered

- **Keep stripping,** as code generation embeds them: the reference copy
  would match what a binary carries, but the corpus renders a binary's own
  `descriptor.proto` when it has one; the reference serves reading, and the
  official source is what a reader expects.

## Measured outcome

2026-12-03, protoc 36.2, same protoback, stripped against retained:
the scoring graph `wkt.rkyv` identical (G2); the rendered `descriptor.proto`
gains its 12 declarations; the schema database grows (26,241 → 26,883
bytes) and the index's offsets move.
