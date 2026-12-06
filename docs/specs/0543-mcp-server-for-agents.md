<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0543 — prototools-mcp: an MCP server for agents, P1 tools (guess_type, decode, show_type, address_range)

Status: draft
App: prototools-mcp (new), fdp-scan, prototext, prototools-complete
Refs: docs/specs/0542-byte-ranges-as-input-and-payload-export.md (the
        `FILE@START..END` form, the interface with a disassembler bridge);
        docs/specs/0389-a-negative-score-is-not-a-type.md (min-score: `infer_type`'s three outcomes,
        the verdict here); docs/specs/0155-reproto-schema-db-proto-subdir-and-protolens-proto-root-fallback.md
        (the schema DB's layout)

## Background

Agents reverse-engineering binaries drive our tools from a shell.
prototools shared one such session (one task, done twice): it used
protoscan, protoback, prototext (`list-schemas`, `score`, `decode`,
`is-canonical`) and protolens `export`, typing more than 20 blobs against
two schema databases (one built from the binary, about 3,300 files; one
of about 18,000). What it did by hand, and where it stalled:

1. **Bytes cut out and framing stripped by hand** (`dd`, tag and length).
   0542 fixes this on the command line.
2. **Unbounded text.** A decode is thousands of annotated lines, and type
   guessing prints YAML. The agent parses text and spends context on
   what it skims.
3. **Verdicts left to the reader.** Is a top score clear, or a tie? A blob
   of one `repeated string` field tied more than 500 ways even in the
   smaller database. The agent fell back on grepping `.proto` files.
4. **Which database.** The tools read `PROTOTEXT_DESCRIPTOR_SET`. Comparing
   two databases meant running each command twice, and nothing in the
   output said which database answered.
5. **Looking a type up** meant grepping `.proto` files and following
   imports and nested types by hand.
6. **Positional paths.** protolens' `export /3/1` counts children; a field
   absent in one message shifts every later position.
7. **Addresses to offsets by hand.** A disassembler shows virtual
   addresses; the tools read file offsets. The agent converted between
   them through the executable's segments, a different delta per segment.

An MCP server answers these with structured, bounded results, built on
our libraries rather than on CLI text. prototools builds a thin bridge from
a disassembler on top of it (theirs, not here), passing blobs as
`FILE@START..END`.

## Goals

- **G1.** Four tools, each a task an agent does: `guess_type`, `decode`,
  `show_type`, `address_range`. They return JSON, bounded, saying what they
  left out.
- **G2.** Every result names the database that answered it. A call can
  pick another.
- **G3.** A verdict on every type guess, from `infer_type`'s existing
  outcomes: no new threshold.
- **G4.** Fields addressed by field numbers, not positions.
- **G5.** The protocol is the MCP SDK's business, not ours: its
  revisions, its handshake and cancellation, and the tools' input
  schemas, derived from the Rust types of their arguments.
- **G6.** Measured: the same task before and after, in generic counts.
  P2 and P3 are decided on those numbers.
- **G7.** An ELF virtual address becomes `FILE@START..END` through one ELF
  reader in fdp-scan, the extraction library, beside its other
  containers: no ELF code in the server.

## Non-goals

- **N1.** P2 and P3 (`scan_descriptors`, `use_schemas`, `find_fields`):
  only if G6's numbers ask for them.
- **N2.** Open ends (`FILE@START..`, "find where it ends"). That is 0542's
  part B, its own spec, which will extend `guess_type` and `decode` too.
- **N3.** Filtering candidates by package or type glob, which the session
  asked for to break ties. It belongs to `list-schemas` first, in its own
  spec; the server then exposes it.
- **N4.** Encoding, editing, writing files, building databases. The
  server is read-only.
- **N5.** `.proto` source text in `show_type`. protoback's renderer is in
  its binary crate; `show_type` gives the structure.
- **N6.** Transports other than stdio. An MCP client starts the server
  itself.
- **N7.** Decoders for envelope formats (a compressed payload in a
  `bytes` field). That is a separate request.
- **N8.** An ELF layer in fdp-scan's origins. Origins are recorded in
  git-seriate-fdp's snapshots, and code reads their layers (gzip or not,
  for the Go registrant lookup); a segment needs no opening, so a layer
  would change every recorded origin of an executable for nothing.
  Origins stay as they are.
- **N9.** The reverse mapping in protoscan (`--origin` with section and
  address columns). The reader here provides it (`Elf::place`); the
  option is its own spec.
- **N10.** Reading nested origins back (`gzip@2203648!0..1536`): 0542's
  stretch goal, its own spec, through fdp-scan's walker.
- **N11.** Bytes as they are in memory. `address_range` gives the bytes on
  disk; relocated or patched bytes come from the disassembler, passed as
  `hex` (S3).

## Specification

- **S1. The crate.** `prototools-mcp`, a binary in the workspace, on
  prototext's library (descriptor loading, the scoring graph,
  `infer_type`, decoding), prototext-core, fdp-scan (`elf`, S7) and
  prototools-complete (`range`). It calls the libraries, never the
  command-line tools.
  - **The SDK:** `rmcp`, the official Rust MCP SDK, with features
    `server`, `macros` and `transport-io` (stdio) only; tokio with `rt`,
    `io-std` and `macros` (a current-thread runtime: calls are CPU-bound
    and short); `schemars` for the input schemas.
  - **The lock:** these add about 25 crates (measured 2026-12-06 against
    our lock: tokio, `futures`, `tracing`, `schemars` and their helpers).
    Only `prototools-mcp` depends on them, so no other binary compiles
    them, but the lock that consumers pin holds them. Their versions
    join the bumps we determine jointly with consumers.
  - **Blocking work:** scoring and decoding run on the runtime's blocking
    pool (`spawn_blocking`), so a long call doesn't stall the protocol
    (`ping`, cancellation).
  - stdout carries only protocol messages. Diagnostics go to stderr.
- **S2. The database.**
  - **Default:** the server's `--descriptor-set`, else
    `PROTOTEXT_DESCRIPTOR_SET`, else the built-in well-known types. It is
    said on stderr at start, with its path.
  - **Per call:** a call's `descriptor_set` argument overrides it for
    that call. Loaded databases are kept by canonical path, at most 4,
    least recently used out.
  - **Every result carries `database: {path, files, types}`**, the counts
    from its index.
  - A database without its scoring graph is an error naming the path
    looked for (0540 S3).
- **S3. A blob argument** is an object with exactly one of:
  - `path`: a file or `FILE@START..END`, read by 0542's `range`;
  - `base64`;
  - `hex`.

  Limits:
  - **Roots:** paths must lie under the roots given at start (`--root
    DIR`, repeatable; the working directory by default), after
    canonicalization, symlinks resolved. Anything outside is an error.
    Blobs come from binaries under analysis, so the server reads nothing
    it was not pointed at.
  - **Size:** a blob is at most `--max-blob` bytes (default 64 MiB). A
    larger one is an error giving both sizes.
- **S4. `guess_type(blob, top = 5, descriptor_set?)`.**
  - **Returns** `{database, blob: {source, len}, verdict, margin, tied,
    candidates, omitted}`. Each candidate is `{type, score, matched,
    unknown, out_of_range, non_canonical, mismatches, truncated,
    packing}`, the counters `list-schemas --detailed-score` prints, best
    first, at most `top`.
  - **`verdict`,** from `infer_type` with the default floor (min-score 0):
    - `clear`: a unique winner at or above the floor;
    - `ambiguous`: a tie at the top, with `tied` the number of types in
      it (all of them counted, `top` listed);
    - `none`: the winner is below the floor, or every candidate is
      vetoed.
  - **`margin`:** the winner's lead over the next score. It is reported,
    never judged: a small lead on a short blob is the reader's call, with
    the counters beside it.
- **S5. `decode(blob, type?, field?, max_depth = 4, max_fields = 200,
  cursor?, descriptor_set?)`.**
  - **Without `type`:** S4 first. A verdict other than `clear` returns
    S4's result and decodes nothing.
  - **`field`:** a path of field numbers, `3/1`, with `[i]` for the i-th
    occurrence of a repeated field, `3[2]/1`. It decodes that field's
    value as the root.
  - **Returns** `{database, type, verdict?, blob, fields, truncated,
    cursor?}`. Each field is `{number, name?, wire_type, type?, at:
    [start, end], value | children | payload}`.
  - **Offsets** (`at`) are relative to the blob. When the blob is a
    `path`, `blob.range` gives its place in the file.
  - **Values:**
    - an integer that doesn't fit in 53 bits is a JSON string;
    - a string is UTF-8 text when it is valid UTF-8, hex otherwise;
    - `bytes` give the first 64 bytes in hex, their length and `payload`;
    - `payload` is the value's place as `FILE@START..END` (0542 S8)
      for a `path` blob, for the next call.
  - **Budgets:** `max_depth` stops descent, and the cut nodes are listed
    with their `at`. `max_fields` stops the walk, and `cursor` resumes it.
    The cursor is opaque and stateless: the walk's position, encoded with
    the arguments' hash, refused if they changed.
  - **Built on prototext-core's decoding,** not on its text.
- **S6. `show_type(name, depth = 1, descriptor_set?)`.**
  - **`name`:** a fully qualified name, or a short one. A short name
    matching several types returns their full names (at most 20, and how
    many there are) and nothing else.
  - **Returns** `{database, type, kind: message | enum, file, package,
    fields | values, nested, extensions, references}`.
    - **fields:** `{number, name, label, type}`;
    - **values:** for an enum, `{number, name}`;
    - **extensions:** those extending it, `{number, name, file}`, from
      the index's extension keys;
    - **references:** the types its fields use, shown the same way to
      `depth`, each once.
- **S7. `fdp_scan::elf`, the ELF reader.** A module of fdp-scan that knows
  nothing of descriptors. Scanning is unchanged: bytes in, ranges out.
  ```rust
  pub struct Elf { /* segments (PT_LOAD), sections */ }
  impl Elf {
      pub fn parse(data: &[u8]) -> Result<Option<Elf>, Malformed>;
      pub fn read(file: &mut (impl Read + Seek)) -> Result<Option<Elf>, Malformed>;
      pub fn file_range(&self, vaddr: u64, len: u64) -> Result<Range<u64>, Unmapped>;
      pub fn place(&self, range: Range<u64>) -> Place<'_>;
  }
  pub struct Place<'a> { pub section: Option<&'a str>, pub vaddr: Option<u64> }
  ```
  - **Formats:** ELF32 and ELF64, little and big endian. `Ok(None)` is
    "not an ELF", no error. A malformed header is `Malformed`, saying
    which table.
  - **`read`** reads the headers and tables only, so a large executable
    is not read whole.
  - **`file_range`:** `offset = vaddr − p_vaddr + p_offset` in the
    `PT_LOAD` segment holding `vaddr`. `Unmapped` says why it can't map:
    no segment holds the address; the bytes are past the segment's file
    size (`.bss`); or the range runs past the segment's end.
  - **`place`:** the section and address of a file range, for display
    (N9).
  - Parsed by hand on the ELF specification's layout: two fixed headers
    and two tables, no new crate.
- **S8. `address_range(path, vaddr, len)`.**
  - **Arguments:** `path`, an executable under the roots (S3); `vaddr`
    and `len`, each an integer or a string in decimal or `0x`
    hexadecimal.
  - **Returns** `{range: "FILE@START..END", segment: {vaddr, offset,
    file_size}, section?}`, for `decode` and `guess_type` to read.
  - **Errors:** not an ELF, or S7's `Unmapped` reason.
  - **Its description says** that the bytes are those on disk (N11).
- **S9. Bounds.**
  - **Size:** a result is at most `--max-result` bytes of JSON (default
    64 KiB). Past it, `decode` stops with a cursor, and the others cut
    their lists and say how many were omitted.
  - **Time:** a call has a deadline (default 10 s). Past it, the call
    fails with what it was doing.
- **S10. Errors.** A failed call is a tool result with `isError: true`
  and the message. Protocol errors are JSON-RPC errors. A panic in a call
  is caught and reported as a failed call, and the server keeps running.
- **S11. Descriptions.** Each tool's description is at most 3 sentences,
  plus its input schema, because they cost context in every session. The
  size of `tools/list`'s response is measured and stated under Measured
  outcome.
- **S12. G6, the measurement.**
  - **Before:** prototools reruns their task with the CLI at 0542, with
    counting on.
  - **After:** the same task with the server.
  - **Recorded, as generic counts only:** tool calls, tokens, hand steps
    (bytes cut, framing stripped, `.proto` files grepped, the same command
    run against two databases), wrong decodes, and ties left unresolved.
  - Both sides run the same public binaries: the revision announced with
    this spec.

## Alternatives considered

- **JSON-RPC written by hand on `serde_json`** (no new crate: five
  methods over stdio): we would then track the protocol's revisions, its
  handshake and cancellation, and write each tool's input schema beside
  its argument type, where the two can drift. The SDK's ~25 crates are
  confined to one binary.
- **A subcommand of prototext:** prototext would carry a server and its
  arguments, and every prototext user would have them in `--help`. A
  binary of its own is opt-in.
- **A Python server over our pyo3 bindings:** a second runtime for agents
  to install, and the bindings don't cover decoding into a tree.
- **Wrapping the CLI's text:** that is the problem being fixed (Background
  2, 3).
- **Verdict thresholds** (a margin or a minimum score that makes a guess
  "clear"): any constant would be fitted to the corpora we have. The
  outcomes `infer_type` already computes need no constant beyond min-score
  0, documented since 0389.

## Test plan

1. `handshake` — `initialize`, `tools/list` and an unknown method over a
   piped stdin: four tools, each with an input schema, and the SDK's
   error for the unknown method.
2. `guess_type_verdicts` — fixtures with a clear winner, a tie, and
   everything below the floor: `clear` with its margin, `ambiguous` with
   the full `tied` count past `top`, `none`.
3. `decode_budgets_and_cursor` — a message deeper than `max_depth` and
   wider than `max_fields`: the cut nodes are listed; following the
   cursors gives the whole message once; a cursor with changed arguments
   is refused.
4. `decode_field_by_number` — `3[2]/1` picks what protolens' positional
   path picks on the same blob, and still does with an earlier optional
   field absent.
5. `decode_payload_feeds_back` — a `bytes` field's `payload` given back
   as a `path` decodes as that value.
6. `show_type_short_name` — a short name with one match and with several,
   references to `depth`, extensions listed.
7. `roots_and_limits` — a path outside the roots, through `..` or a
   symlink, is refused; a blob over `--max-blob`, and a result over
   `--max-result`, behave as S3 and S9 say.
8. `database_named` — every result names its database, and a per-call
   `descriptor_set` answers from that one.
9. `elf_file_range` (fdp-scan) — ELF files built in the test, 32- and
   64-bit, both endiannesses, two `PT_LOAD` segments with different
   deltas: an address in each maps to its offset; `.bss`, a gap between
   segments, and a range across a segment's end are each refused with
   their reason; a non-ELF is `None`; a truncated table is `Malformed`.
10. `elf_place` (fdp-scan) — a file range's section and address, and
   `file_range` of that address gives the range back.
11. `address_range_feeds_decode` — a message embedded in a built ELF's
   data at a known address: `address_range`'s result given to `decode`
   decodes it.

## Measured outcome

Filled in at implementation, and again with G6's numbers.
