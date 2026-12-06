<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0548 — candidates by name, decoded fields for scripts, members read back, and what `--inflate` costs

Status: implemented, except S14's fix (see Measured outcome)
Implemented in: 2026-12-06
App: prototext (list-schemas, decode), prototext-pyo3, prototools-mcp,
        prototools-findings, prototools-members (new), prototools-complete
        (byte ranges), fdp-scan (inflate), protoscan, protolens
Refs: docs/specs/0543-mcp-server-for-agents.md (N3, the candidate filter
        deferred to list-schemas first, made a goal here; S5, decode's
        field list, which moves to a library);
        docs/specs/0547-mcp-after-run-4-paths-filters-batches.md (N1, the
        cost of `--inflate`, left to this spec; S11, its closing line);
        docs/specs/0480-fdp-scan-inflates-zip-and-gzip-members.md (the
        member walk and its origins, `gzip@16!0..12`, S6);
        docs/specs/0542-byte-ranges-as-input-and-payload-export.md
        (`FILE@START..END`, which this spec extends to protoscan's whole
        origin)

## Background

prototools' run 4 (0543's measurement) left requests that need more than
revision A (0547):

1. **Ties among unrelated types.** A small message ties with hundreds or
   thousands of types (700 to 6,800 in run 4), most from packages the
   agent knows are irrelevant. 0543 N3 deferred a candidate filter.
2. **Text parsed back.** The agent decoded five policy files and a
   54,000-line message with `prototext decode`, then wrote six Python
   scripts to parse the text: protobuf text format with our `#@`
   annotations, which no standard library reads. The server's `decode`
   gives a field list, but bounded to `--max-result`, and the bulk work
   stayed in scripts.
3. **Members not read back.** `protoscan --inflate --origin` reports a
   descriptor inside a member by its origin, `gzip@16!0..12` (0480 S6).
   prototext, protolens and the server take `FILE@START..END` on the
   file's raw bytes only: what protoscan prints can't be given back. The
   agent decompressed by script. The binary also held zstd and brotli
   data, which no tool of ours reads.
4. **`protoscan --inflate` cost 3 min 38 s** on a 390 MB binary where the
   plain scan takes 15 s, for the same descriptors. Plain `protoscan`
   runs one scan (`fdp_scan::scan`); `--inflate` adds the member walk
   (`fdp-scan/src/inflate.rs`): every real member decompressed and its
   contents scanned again; every chance match of a gzip or zip header
   attempted, some decompressing megabytes before their check fails; a
   CRC over every stored zip member. Which dominates is not measured.

## Goals

- **G1.** Candidates can be restricted by type name and by file name,
  everywhere types are ranked; the left-out types are not scored.
- **G2.** A script gets a decode's fields as native values, without
  parsing text; the server and the script read one walk.
- **G3.** Every origin protoscan prints is an input of prototext,
  protolens and the server, as `FILE@ORIGIN`: one notation, no other.
- **G4.** zstd, brotli and Snappy data can be read where an origin names
  it; zstd frames are also found by `--inflate`.
- **G5.** The cost of `--inflate` over the plain scan is measured, its
  cause named, and fixed if the fix is in the member walk.

## Non-goals

- **N1.** A JSON (or YAML) output format for `prototext decode`. JSON has
  no bytes type, loses integers above 2^53 in common readers, has no NaN
  or infinities, and can't hold a string field's invalid UTF-8, so a
  field list in JSON needs a convention for each; it also can't be
  encoded back, which the annotated text format can. The scripts that
  wanted it are Python, and G2 serves them with native values. The
  server keeps its JSON, which MCP requires.
- **N2.** Any change to the text renderer. G2's walk reads the span
  index the renderer already produces (0543 S5), as the server does.
- **N3.** Type inference or protolens decompressing on their own. They
  read the bytes they are given; a member is read only when its origin
  is given (G3).
- **N4.** `--inflate` searching for brotli or Snappy data: neither has a
  magic number, so every offset would be a candidate.
- **N5.** Any cost when `--inflate` is absent: protoscan's plain branch
  (`if !cli.inflate`) stays the plain scan.
- **N6.** Riegeli files as members: a candidate for revision C (spec
  0549 S8-S9).

## Specification

### Candidates by name (G1)

- **S1.** `--candidates GLOB`, repeatable, matches a type's full name
  (`foo.bar.*`, `*.Config`); `--candidate-files GLOB`, repeatable,
  matches the name of the file defining the type (`foo/bar/*.proto`). A
  type is a candidate when it matches any pattern given; with none, every
  type is, as now. Globs are `*` (any run of characters, `.` and `/`
  included) and `?`; no other syntax.
- **S2.** The filter becomes a subset of the scoring graph's roots,
  scored with `score_subset` (prototext-graph). The type-to-file map is
  read from the database's index (the lazy pool's file spans), not by
  loading every file.
- **S3.** Where: prototext's `list-schemas` and `decode` (its inference);
  the server's `guess_type`, `decode` (when it guesses) and `findings`
  (`candidates`, `candidate_files` arrays); `protolens findings` and
  protolens' own inference. The TUI's heat cues keep every candidate.
- **S4.** A filter matching no type is an error naming the patterns
  (`no candidate type matches no.such.*`). Every result says it was
  filtered: list-schemas' entry carries `candidates:` with `patterns:` and
  `types:`, and the server's results `restricted_to: {"patterns": [..],
  "types": N}` (not `candidates`, which `guess_type` already uses for its
  ranking). A verdict among the candidates is one among them only, and
  the arguments' descriptions say so.
- **S4b.** findings among candidates scores each node against the
  candidates and the node's own current type, so that a node is judged
  against the candidates instead of found a mismatch only because its
  type was left out. protolens' inference among candidates does not seed
  the root range's heat cues (those keep every type).

### Decoded fields for scripts (G2)

- **S5.** The server's field walk (0543 S5: path, depth, number, name,
  wire type, type, offsets, value) moves from prototools-mcp into
  prototools-findings, as a Rust iterator of fields with typed values
  (integers as integers, bytes as bytes, strings with their raw bytes
  when not UTF-8). It reads the renderer's span index; the renderer
  doesn't change (N2).
- **S6.** Two front ends over it, nothing else:
  - the server turns the fields into its JSON, as now (its results
    don't change);
  - prototext-pyo3 gains `decode_fields(data, schema=None, field=None)`
    (the module's convention: data first, the `SchemaHandle` of
    `register_schema` optional), returning a list of `dict`s with the
    same members, values native (`int` of any size, `float`, `bool`,
    `str`, `bytes`, an enum as `{number, name}`), unbounded. `at` and
    `payload` are `(start, end)` tuples.
- **S7.** The CLI gains nothing for this; `prototext decode`'s help (and
  so its man page) points scripts to `decode_fields`. The Python package
  has no README; the function's docstring, in its stub, is its
  documentation.

### Members read back (G3, G4)

- **S8.** A byte range is `FILE@ORIGIN`, where ORIGIN is exactly what
  `protoscan --origin` prints for a descriptor (0480 S6): `START..END`
  (today's form) or a chain of layers then a range, `gzip@16!0..12`,
  `zip@7340032!assets/api.binpb!0..40`, with protoscan's escaping in zip
  names, or a chain alone for the whole member (`FILE@gzip@16`).
  prototools-complete parses it once for prototext, protolens and the
  server. The layers' formats move from fdp-scan into a new crate,
  prototools-members (zip and gzip headers and checks, deflate, class
  strings, the origin type and its text), below prototext: fdp-scan
  depends on prototext, so prototext could not read origins through
  fdp-scan. fdp-scan's walk and every reader of an origin use the same
  code, so a layer is read back the way `--inflate` read it, its checks
  included.
- **S9.** Three layer kinds are added, no C library: `zstd@N` (`ruzstd`,
  its frame checksum compared, which the crate computes but leaves to
  its caller), `brotli@N` (`brotli-decompressor`), `snappy@N`. N is where
  the compressed data starts in the enclosing buffer. Raw Snappy records
  its decompressed length but not its compressed one, and the `snap`
  crate's decoder must be handed the exact block, so it can't say where a
  block ends: Snappy is read by our own decoder (about a hundred lines,
  from the format description), which decodes until the length is
  reached. No other notation is introduced.
- **S10.** `--inflate` finds zstd frames by their magic (`28 b5 2f fd`)
  as it finds gzip members, under the same limits (0480), and reports
  them as `zstd@N`. zstd often keeps literals in the clear, so a
  descriptor in a frame is also in the enclosing buffer's bytes: as for a
  stored zip member (0480), frames are decoded before their buffer is
  scanned, and a descriptor inside one is the frame's to report. A frame
  not read (a limit) leaves its clear bytes the buffer's. brotli and
  Snappy are read only when an origin names them (N4). The closing line
  of 0547 S11 counts zstd too: `members read: zip N, gzip N, zstd N,
  class N`.
- **S11.** A result on a member's bytes gives offsets in the decompressed
  bytes and its origin as given; the server's `payload` ranges inside it
  are chains too (`FILE@gzip@16!12..20`), so they feed back as well.
- **S12.** The new crates enter the lock (0545: it grows, nothing moves):
  `ruzstd`, `twox-hash` (its checksum), `brotli-decompressor`,
  `alloc-no-stdlib`, `alloc-stdlib`. Cargo moved bindgen's edge to
  itertools (0.10.5 to 0.11.0) when resolving them, as in 0543; the lock
  guard caught it and the edge was pinned back. `workspace-hack` is
  unchanged. Consumers rebuild their dependencies once.

### What `--inflate` costs (G5)

- **S13.** The measurement, with the user's go-ahead (the host runs
  other workloads): `protoscan` and `protoscan --inflate` on our largest
  ELF files (the release `protolens` binary, libclang from the dev
  shell), three runs each on an idle machine, then a profile (`perf
  record`) of `--inflate`, split into the three costs of the background.
  prototools' 0547 S11 line on their binary says whether real members
  are involved there; they time the fix on it.
- **S14.** The fix is decided from the profile and recorded here. The
  target: `--inflate` on a binary with no member costs at most 1.5 times
  the plain scan. If the cost is outside the member walk, the spec says
  so and stops at the measurement.

## Alternatives considered

- **`prototext decode --format jsonl`** (this spec's first draft): N1's
  limits, for a format the scripts didn't need; Python objects carry the
  values as they are.
- **A package option instead of globs.** A package is a prefix of the
  full name, which `--candidates 'foo.bar.*'` says. Files are kept
  separately: a file's path and its package often differ.
- **Filtering the ranking after scoring.** Same ranking, but every type
  scored: the cost the filter is meant to save.
- **A decompression suffix, `FILE@START..END:zstd`** (an earlier draft
  of revision C): a second notation for what protoscan already writes as a
  layer.
- **zstd through the C library.** Faster, but a C build in every
  consumer's derivation, for a decoder that is not where the time goes.

## Test plan

1. `candidates_by_name` (prototext): list-schemas with `--candidates`
   and `--candidate-files` ranks only matching types; a pattern matching
   nothing fails naming it.
2. `inference_among_candidates`: a blob tying between two types decodes
   clearly when one is left out, and says it was filtered.
3. `server_candidates` (prototools-mcp): guess_type and findings with
   `candidates`; the result's `candidates` member.
4. `fields_walk` (prototools-findings): the walk, moved; the server's
   `decode` results unchanged (its tests as they are).
5. `decode_fields` (prototext-pyo3, pytest): a fixture with a nested
   message, an unknown field, a bytes value, a 64-bit integer and a
   string that isn't UTF-8; native values.
6. `origins_read_back` (protoscan, through prototools-complete and
   prototext's command line): every origin `protoscan --inflate --origin`
   prints on a fixture with a gzip member and a stored zip member (its
   name escaped) holding a gzip member is given back, reads the
   descriptor protoscan found, and prints back as given.
   `members_read_back` (prototools-mcp): a blob by `FILE@gzip@3`, and a
   payload inside it, a chain, fed back.
7. `layers_decoded`, `a_bad_layer_says_which`, `a_chain`
   (prototools-members): `zstd@N`, `brotli@N`, `snappy@N`, `gzip@N`; the
   zstd and brotli streams those of the reference `zstd` and `brotli`
   tools, kept as hex text with the commands that made them, Snappy
   written by hand, gzip by flate2's encoder; a corrupt zstd checksum, a
   missing header and a limit fail naming the layer.
8. `inflate_finds_zstd` (fdp-scan, protoscan): a zstd frame in a buffer
   is read under the limits, reported `zstd@N`.
9. S13's measurement, recorded below, before and after the fix.

## Measured outcome

**`--inflate`'s cost (S13), 2026-12-06,** on the 12-core development VM,
not idle but lightly loaded (load average about 1), protoscan at the
`quick` profile, three runs each, wall clock (the first run of a file
reads it cold and is left out):

| input | size | plain | `--inflate` |
|---|---|---|---|
| libLLVM 21.1.8 | 188 MB | 0.37-0.89 s | 0.46-0.49 s |
| libclang 21.1.8 | 48 MB | 0.05-0.09 s | 0.06-0.11 s |
| protolens (quick) | 9.5 MB | 0.02 s | 0.02 s |
| libLLVM + a zip of 5,598 deflated members (69 MB inflated) | 213 MB | 0.26-0.41 s | 0.53-0.85 s |

None of the three binaries holds a member (`members read: none`):
there, `--inflate` costs about 1.3 times the plain scan, within S14's
target of 1.5. With 5,598 real members it costs about twice, for 69 MB
inflated and scanned besides the input. A profile of that last run
(`perf record`): the descriptor scan 36 %, zlib's inflate 28 %, the
search for member signatures (`memchr`, three magic numbers) 20 %,
UTF-8 checks 7.5 %; no part out of proportion.

**prototools' slowdown is not reproduced:** 3 min 38 s against 15 s on
their 390 MB binary. Their plain scan is itself about 20 times slower
per byte than ours on libLLVM (15 s for 390 MB, against 0.4 s for
188 MB), so their binary is dense in what the scanner examines, and
whatever it inflates is likely as dense, up to `--max-total` (1 GiB).
That is a hypothesis, not a measurement. S14's fix is therefore not
decided here: it needs prototools' 0547 S11 line on their binary (how
many members were read and skipped) and a profile of the run (`perf
record -g`, function names only), which we have asked for.

The rest of this spec is implemented and tested as its test plan says
(prototext 2 tests, prototools-mcp 2, prototools-findings 1, pytest 1,
prototools-members 11, fdp-scan 1, protoscan 1, among suites that pass
whole).
