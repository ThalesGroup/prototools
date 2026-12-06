<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0543 — prototools-mcp: an MCP server for agents, P1 tools (guess_type, decode, show_type, address_range, findings)

Status: implemented
Implemented in: 2026-12-06
App: prototools-mcp (new), prototools-findings (new), protolens, fdp-scan, prototext,
     prototools-complete
Refs: docs/specs/0542-byte-ranges-as-input-and-payload-export.md (the
        `FILE@START..END` form, the interface with a disassembler bridge);
        docs/specs/0389-a-negative-score-is-not-a-type.md (min-score: `infer_type`'s three outcomes,
        the verdict here); docs/specs/0155-reproto-schema-db-proto-subdir-and-protolens-proto-root-fallback.md
        (the schema DB's layout); docs/specs/0138-protolens-main-pane-inference-heat-cue.md
        (the heat cue), 0154 (`best` and `current`), 0217 (the sweep), 0310
        (a cut range), 0331 (the Findings view)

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
8. **The heat cues out of reach** (found in prototools' third run, the
   "before" of G6). protolens' Findings view marks every node whose bytes
   another type fits better (Mismatch) or as well (Tie), but only in the
   TUI: neither `export` nor `script` runs that sweep. The agent never
   found it, and did it by hand: it spotted the unknown or opaque
   length-delimited fields itself, cut each one's range out, and ran
   `list-schemas` on it, one node at a time.

An MCP server answers these with structured, bounded results, built on
our libraries rather than on CLI text. prototools builds a thin bridge from
a disassembler on top of it (theirs, not here), passing blobs as
`FILE@START..END`.

## Goals

- **G1.** Five tools, each a task an agent does: `guess_type`, `decode`,
  `show_type`, `address_range`, `findings`. They return JSON, bounded, saying what they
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
- **G8.** The Findings sweep runs without a terminal: in the server
  (`findings`) and on the command line (`protolens BLOB findings`). One
  definition of a finding serves both and the TUI, so the three can't
  disagree.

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
- **N12.** Re-decoding under the best type. A finding is reported under
  the current typing; the nodes below a Mismatch are those of the current
  type, as in the TUI. Following a finding is a `decode` with
  one of `best_types`.
- **N13.** Changes to the TUI's heat cues: what they show, their
  scheduling (visible nodes first), their caches. The TUI only calls the
  shared rule.

## Specification

- **S1. The crate.** `prototools-mcp`, a binary in the workspace, on
  prototext's library (descriptor loading, the scoring graph,
  `infer_type`, decoding), prototext-core, fdp-scan (`elf`, S7),
  prototools-findings (S13) and prototools-complete (`range`). It calls the libraries, never the
  command-line tools.
  - **The SDK:** `rmcp`, the official Rust MCP SDK, with features
    `server`, `macros` and `transport-io` (stdio) only; tokio with `rt`,
    `io-std`, `macros`, `sync` (the engine's replies) and `time` (S9's
    deadline), on a current-thread runtime; `schemars`, as rmcp
    re-exports it, for the input schemas.
  - **The lock:** these add 33 crates (measured at implementation: rmcp
    and its macros, tokio, `futures`, `tracing`, `schemars`, `jiff`, and
    a second line of `sha2` and its helpers).
    `prototools-mcp` is a workspace member, built with the rest, so our
    libraries are compiled once (the user's choice, 2026-12-06, over a
    Cargo project of its own like demo/bobapp, which would compile them a
    second time). The cost falls on everybody else: Cargo unifies
    features across the workspace, so `workspace-hack` takes the features
    rmcp asks for (serde's and serde_json's `rc` and `alloc`, indexmap's
    `serde`, mio's `net`, typenum's `const-generics`), every binary and
    every consumer's layers are built with them, and rmcp, tokio and
    their crates are in `depsCache` and in the lock consumers pin. Their
    versions join the bumps we determine jointly with consumers. No
    package already locked moves: cargo's first resolution moved bindgen's
    `itertools` edge (0.10.5 to 0.11.0) and the `futures` crates (0.3.32
    to 0.3.34), and both were pinned back; rmcp takes `futures` 0.3.32.
  - **The engine:** the work runs on one thread of its own, which owns
    the loaded databases (a descriptor pool and its on-demand loader
    are not shared between threads); the protocol side hands it one call
    at a time and awaits the reply with S9's deadline, so a long call
    doesn't stall the protocol (`ping`, cancellation). It has the
    scoring walk's stack reservation.
  - stdout carries only protocol messages. Diagnostics go to stderr.
- **S2. The database.**
  - **Default:** the server's `--descriptor-set`, else
    `PROTOTEXT_DESCRIPTOR_SET`, else the built-in well-known types. It is
    said on stderr at start, with its path.
  - **Per call:** a call's `descriptor_set` argument overrides it for
    that call. It lies under the roots (S3), like any file a call names.
    Loaded databases are kept by canonical path, at most 4, least
    recently used out.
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
  - **`field`:** a path of field numbers, `3/1`, with `[i]` for the
    occurrence of a field, from 0, `3[2]/1`; `3` is `3[0]`. Paths in
    results write `[i]` when the field occurs more than once. It decodes
    that field and what is under it.
  - **Returns** `{database, type, verdict?, blob, fields, truncated,
    cursor?, remaining?}`. `fields` is flat, in document order: each is
    `{path, depth, number, name?, wire_type, type?, at: [start, end]}`
    with `value`, or `hex`, `len` and `payload`, or, for a message,
    `fields` (how many are under it), `payload` and `cut` when the depth
    budget stopped there. A flat list keeps the cursor an index and the
    size budget a sum; `path` and `depth` give the nesting.
  - **Offsets** (`at`, the field's whole record) are relative to the
    blob. When the blob is a `path`, `blob.range` gives its place in the
    file.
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
  - **Time:** a call has a deadline (`--deadline`, default 10 s). Past
    it, the call fails, naming the tool; the engine finishes it before
    the next call. `findings` stops its sweep at 80 % of the deadline and
    returns what it found, with a cursor, rather than failing.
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

- **S13. `prototools-findings`, the shared library** (a new crate, on
  prototext-core and prototext-graph). What defines a finding moves out of
  protolens' TUI, unchanged; what schedules the TUI's work stays there:
  - **the nodes:** prototext-core's `decode_and_render_indexed` already
    gives each node's span, kind, wire type and current type. A node is
    swept when it is length-delimited or a group: the nodes the TUI gives
    a cue, declared strings included (0335's `inference_applies` only
    hides the TUI's "nothing fits", which is no finding). Scalars, which
    the TUI also lets one override, are not: nothing message-typed fits
    them. Packed runs and Any or MessageSet wrappers (field number 0)
    have no field path, and are left out.
  - **`best`:** the top score among the non-vetoed roots and how many
    types share it, from prototext-graph's scoring of the range against
    every root, ranked in the sweep's order (score, then name). This is
    what protolens' sharded sweep computes, bit for bit (0217, 0262 S4);
    the sweep itself, its division among cores and its seating on the
    TUI's cores (0264, 0269), stays in protolens. The library divides
    its work by node instead: each node's roots on one thread, the nodes
    shared among a thread ceiling.
  - **`current`:** the current type's exact score on the range (0154's
    `inferred_score`), `None` when it is vetoed or the node has no type
    (an unknown field).
  - **the rule:** 0154's classification, moved from `tui/heat_cue.rs`
    (`derive_stats` and the Mismatch and Tie arms of `heat_display`):
    **Mismatch** when `current` is `None` or below `best`; **Tie** when
    they are equal and more than one type shares `best`; otherwise
    settled, no finding. Every candidate vetoed is settled too.
  - **the options:** the caller's `ScoringOpts` (protolens' packing
    penalty, 0371 S10), and a range ending where the bytes end scored as
    cut (0310 S7), as in the TUI.

  protolens' TUI calls the moved rule; its sweep, worker, tiers and
  caches stay where they are (N13). Its heat-cue tests must pass
  unchanged.
- **S14. A finding** is one record:
  ```
  {path, at: [start, end], range?, kind: mismatch | tie,
   current_type?, current_score?, best_types, best_score, tie_count}
  ```
  - **`path`:** field numbers, S5's syntax (`3[2]/1`), so it feeds
    `decode`'s `field`.
  - **`range`:** `FILE@START..END` (0542) when the blob is a file, for
    `guess_type`, `decode` and `list-schemas`.
  - **`best_types`:** the types sharing `best_score`, at most 5, best
    first in the sweep's order; `tie_count` counts them all.
  - **`current_type` and `current_score`** are absent for an unknown
    field and for a vetoed current type respectively.
  - **Order:** outermost first, then by offset, so a cut by a budget
    keeps the nodes that contain the others.
- **S15. `findings(blob, type?, field?, max_nodes = 200, cursor?,
  descriptor_set?)`**, the server's tool.
  - **The root type:** `type`, else S4's verdict, as `decode` does (S5):
    a verdict other than `clear` returns S4's result and sweeps nothing.
  - **`field`:** sweeps only that subtree.
  - **Returns** `{database, type, blob, swept, findings, omitted,
    cursor?}`: `swept` the number of nodes swept, then the findings.
  - **Budgets:** each swept node costs a sweep over every root, so
    `max_nodes` caps the nodes swept, not the findings, and `cursor`
    resumes, on S5's stateless model. S9's size and deadline apply; past
    the deadline the call returns what it found, with a cursor, rather
    than failing.
  - `decode` stays as it is, with no hint: a hint would cost the sweep on
    every decode.
  - **Its description says** what Mismatch and Tie mean, in one sentence.
- **S16. `protolens BLOB findings`**, the command line.
  - **Options:** `--type` (else the root type protolens infers, as its
    TUI does), `--field PATH`, `--max-nodes N` (default: no limit), the
    database as for every protolens command.
  - **Output:** one finding per line in JSON (S14), then a last line
    `{swept, findings}`. A blob given as `FILE@START..END` gives ranges
    in the file.
  - **Exit status:** 0 whether or not there are findings; a failure is
    reported as protolens reports one.
  - The help text and protolens' man page name the Findings view, so an
    agent reading `--help` finds it.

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
- **The findings in protolens' crate, given a library target:** the
  server would compile ratatui, tree-sitter and the TUI's other crates to
  reach a rule and a loop. In prototext's library: prototext doesn't
  depend on the rule's other user, protolens, and protolens doesn't
  depend on prototext. A small crate both depend on is the one place the
  rule can live.
- **Moving protolens' sharded sweep into the library:** its seating
  (the fast cores, the drawing thread's core lent to the sweep) is the
  TUI's, and a batch over many nodes is better divided by node than by
  root. The two give the same numbers; test 14 checks the library
  against the sweep on the same ranges.
- **A hint in `decode`** (prototools' other suggestion): it saves a call,
  but makes every decode pay a sweep per node, and `decode` is the cheap
  call.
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
4. `decode_field_by_number` — `4[2]/1` picks the third occurrence's
   field 1, and still does with an earlier optional field absent, where
   a positional path would shift.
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
12. `findings_rule` (prototools-findings) — the classification on given
   `best`/`current`: Mismatch (below, vetoed, untyped), Tie (equal,
   shared), settled (unique, all vetoed).
13. `findings_sweep` (prototools-findings) — a fixture with an unknown
   length-delimited field holding a message of another type, and a field
   whose bytes two types fit equally: one Mismatch with that type in
   `best_types`, one Tie with its count; field-number paths; a varint
   not swept; resuming one node at a time gives the same findings.
14. protolens' existing heat-cue tests (`tui/tests/heat_cue.rs`) pass
   unchanged on the moved code; `findings_match_the_sweep` (protolens) —
   on test 13's fixture, each finding's `best` equals the sharded sweep's
   on its range; `findings_cli` — `protolens B findings`
   gives test 13's findings as JSON lines, with file ranges for a
   `FILE@START..END` blob, and its `path` given to `decode`'s `field`
   picks the same node.
15. `findings_budgets` (server) — `max_nodes` and the cursor: following
   the cursors gives every finding once; a non-`clear` verdict without
   `type` sweeps nothing.

## Measured outcome

At implementation (2026-12-06), with G6's numbers to follow from
prototools' run 4:
- **`tools/list`:** 6,475 bytes of JSON for the five tools (S11).
- **The lock:** 33 crates added, all under `prototools-mcp` (S1).
- **Tests:** the server's ten (test plan 1-8, 11, 15) over a pipe, on
  descriptor.proto's own types; fdp-scan's three ELF tests on files
  built in four shapes; the findings library's two; protolens'
  `findings_cli` and `findings_match_the_sweep` (every sub-range of the
  sweep's fixture, cut or not, ranks the same both ways). protolens'
  existing tests, heat cues included, pass unchanged on the moved rule.
- **Changed on the way:** `Elf::read` returns `ReadError` (I/O or
  `Malformed`): an I/O error is not a malformed file. Identical-range
  sharing was dropped from S14: a node's payload never equals its
  child's, which carries a tag. prototext's `infer_type` is split into
  `rank_types` and `judge_ranking`, so `guess_type` lists the ranking it
  judges and shares its verdict.
