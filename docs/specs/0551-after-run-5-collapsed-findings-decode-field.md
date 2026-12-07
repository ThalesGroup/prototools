<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0551 — after run 5: findings collapsed under an untyped node, decode by field path, a shorter show_type, chained origins read back

Status: implemented
Implemented in: 2026-12-07
App: prototools-findings, prototools-mcp, protolens (findings, export),
        prototext (decode), prototext-graph (candidates), protoscan (tests)
Refs: docs/specs/0543-mcp-server-for-agents.md (S5, decode's field
        paths; S6, show_type; S15, findings);
        docs/specs/0547-mcp-after-run-4-paths-filters-batches.md (S5,
        findings' `field`; path errors naming the root);
        docs/specs/0548-candidates-by-name-decoded-fields-members-read-back.md
        (S1-S4, candidates; S5, the field walk; S8-S10, origins read back
        and the zstd, brotli and Snappy layers)

## Background

prototools' run 5, on revision A, and their first use of revision B
(0548) ask for four small things.

1. **Findings under an untyped node.** An extension unknown to the
   database has no type (`current_type: null`), and nor has anything
   under it. Each element of its repeated field is swept anyway and
   matched against small generic types: 733 nodes, listed as 57
   findings and then `omitted: 676`. One finding, for the outermost
   untyped node, says all there is to say until someone asks for more.
2. **Field paths on the command line.** The server's `decode` and
   Python's `decode_fields` take `field` (`3[2]/1`), but `prototext
   decode` doesn't, and `protolens export` takes the TUI's positions
   only. Getting a clean text dump of one subtree means computing
   `FILE@START..END` and the field's type by hand.
3. **`show_type` is too large at `depth: 2`** on a wide message: one
   JSON line, above what the agent's harness keeps inline. Separately,
   an agent took `show_type`'s extension list as complete. It is the
   list of extensions *this database* knows.
4. **`no candidate type matches GLOB`** doesn't say which database had
   no match. The agent's shell was pointing at another database. Path
   errors have named the root since 0547.

prototools also asked for a fixture to check a chained origin read back
through a zstd frame: their binary has zstd frames, but none holds a
descriptor. brotli and Snappy have no magic number, so `--inflate` never
finds them; their origins are read back only when named. 0548 tests
each layer alone (`layers_decoded`) and `gzip@N!zstd@M` in the members
crate, but no command reads a chained compressed origin back end to end.

## Goals

- **G1.** `findings` reports one finding for an untyped subtree by
  default, and sweeps nothing under it.
- **G2.** `prototext decode` and `protolens export` take a field path.
- **G3.** `show_type` stays small at any depth, and says its extension
  list is the database's.
- **G4.** A candidates error names the database.
- **G5.** Origins chaining zstd, brotli and Snappy are read back by
  every front end, tested end to end. prototools gets a fixture made by
  the reference tools.

## Non-goals

- **N1.** A text form of `show_type`. A second rendering of the same
  data gives agents one more thing to choose between; S7's summary
  solves the size.
- **N2.** Finding brotli or Snappy with `--inflate`. Without a magic
  number, a search would try every offset and accept noise. A caller
  that knows where they are names them (0548 S9).
- **N3.** lz4, xz, bzip2. They have magic numbers and could join
  `--inflate`, but nobody has met one yet; revision C may take them.
- **N4.** An extension found by its number alone, across the database:
  this needs an index from field number to extension, a design question
  left to revision C.

## Specification

### Findings collapsed under an untyped node (request 1)

- **S1.** A node is *collapsed* when one of its ancestors has no type
  (`current_type` absent) and that ancestor is itself swept. A collapsed
  node is not swept: it is neither scored nor counted in `swept`,
  `omitted` or `--max-nodes`. The rule depends on the render only, not
  on scores, so a cursor resumes on the same nodes.
- **S2.** The outermost untyped node is swept as any node is. Its
  finding gains `collapsed: N`, the number of nodes S1 left out under
  it; the field is absent when N is 0. The result (the server's) or the
  summary line (protolens') also gives `collapsed`, the total under the
  nodes swept, so that nodes under an untyped node that gave no finding
  (every type vetoed) are still counted somewhere.
- **S3.** With `field` (0547 S5), the node `field` names is the top of
  the sweep and doesn't collapse its own children: sweeping with `field`
  set to a collapsed node's path expands it one level. Untyped nodes
  under it collapse theirs as S1 says.
- **S4.** `expand_unknown: true` in the server, `--expand-unknown` in
  protolens' `findings`, turns S1 off: every node is swept, as before
  this spec. Collapsing is the default; the release notes say so,
  because counts change.
- **S5.** The rule lives in prototools-findings, beside `select`, so the
  server and protolens apply the same one.

### Decode by field path (request 2)

- **S6.** `prototext decode --field PATH` (the paths of 0543 S5: `3[2]/1`,
  `3` meaning `3[0]`) prints what `prototext decode FILE@START..END
  --type T` prints, where `START..END` is the field's payload and `T`
  its type: the declared message type, or, for a field with no type,
  no type (a schemaless decode). A field that isn't a message or a group
  is an error saying what it is instead (a varint, a string, ...). The field is found with the
  field walk of 0548 S5 (`prototools_findings::fields`), not anew.
  `protolens export --field PATH` does the same in protolens: `PATH`
  then replaces the positional path, and giving both is an error.
  The lookup by path (`find_field`, with `tree`, `parse_path` and
  `payload_range`) moves to prototext-core, which prototext and the
  findings crate both use, so that prototext doesn't depend on the
  findings crate and the lock doesn't change. The input must be one
  binary file: a text input's offsets are not the file's. When the type
  is inferred and isn't clear, `--type` is asked for.

### show_type (request 3)

- **S7.** The types `show_type` references are described in full at the
  first level only. Beyond it, up to `depth`, each is listed as
  `{type, kind, file, fields}` (`values` for an enum), `fields` being a
  count. Another `show_type` describes one in full.
- **S8.** The description says that the extensions listed are those
  this database knows, within 0543 S11's three sentences.

### The candidates error (request 4)

- **S9.** `Candidates::roots` takes the database's name, and its error
  reads `no candidate type matches GLOB, ... in DATABASE`. Both
  descriptor contexts (prototext's and protolens') pass their path; the
  server's error is prototext's.

### Chained origins read back (G5)

- **S10.** A protoscan test builds a file holding, at known offsets, a
  zstd frame, a brotli stream and a raw Snappy block, each holding a
  serialized `FileDescriptorProto`, the zstd frame inside a stored zip
  member. It checks that `protoscan --inflate --origin` finds the
  descriptor in the zstd frame (`zip@N!NAME!zstd@M!0..L`), and that
  prototext reads back that origin and the two named ones
  (`brotli@N!0..L`, `snappy@N!0..L`) as the same descriptor. The
  compressed bytes come from the reference tools (`zstd`, `brotli`),
  kept as hex text with the commands that made them, as in
  `prototools-members/tests/layers.rs`. The Snappy block is written by
  hand from the format description: one literal.
- **S11.** prototools gets the same file in our notes directory, with
  the commands that made it and the expected origins. It is not
  committed.

## Alternatives considered

- **Collapsing by score**: collapse children only when the untyped
  node's finding is a mismatch. The set of nodes swept would then depend
  on scores, so a cursor computed before scoring couldn't resume on it,
  and a `kind` filter would change what is swept. S1 depends on the
  render alone.
- **Collapsing in the server only.** protolens' `findings` has the same
  flood; one rule in the shared crate (S5) keeps them equal.
- **`--field` printing the field's line only**, as decode renders it in
  its parent. It gives back the parent's indentation and annotations,
  not a document one can decode or diff; S6's output is a decode of its
  own.

## Test plan

1. `collapsed_under_untyped` (prototools-findings): an untyped
   repeated field of 20 messages gives one finding with `collapsed`
   counting the nodes under it; `expand_unknown` gives them all; a
   cursor resumes on the same nodes.
2. `findings_collapse_and_expand` (prototools-mcp): the server's
   `findings`, by default, with `field` on the collapsed node, and with
   `expand_unknown`.
3. `findings_cli` (protolens): `--expand-unknown`, and the text line.
4. `decode_field` (prototext e2e): `decode --field` equals `decode
   FILE@START..END --type T`; an untyped field decodes schemaless; a
   scalar field is an error saying what it is.
5. `export_field` (protolens): `export --field`, and both paths given.
6. `show_type_summarizes_beyond_the_first_level` (prototools-mcp).
7. `candidates_error_names_the_database`: the e2e and server tests of
   0548 assert the database's name.
8. `chained_origins_read_back` (protoscan): S10.
9. The handshake test still checks three sentences (S8).

## Measured outcome

No measurement: these change what is listed, not how fast. Collapsing
sweeps fewer nodes by construction. In the test of plan 1, 2 nodes are
swept instead of 62. The lock is unchanged.
