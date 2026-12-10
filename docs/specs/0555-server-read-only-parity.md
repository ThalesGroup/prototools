<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0555 — the server's read-only parity

Status: implemented
Implemented in: 2026-12-10
App: prototools-mcp; git-seriate, git-seriate-fdp (a dry run writes
        nothing, as an invariant); docs/manual (glossary, inventory)
Refs: docs/specs/0543-mcp-server-for-agents.md (N4: the server is
        read-only; the engine thread, the deadline);
        docs/specs/0552-inventory-of-the-command-lines-and-the-server.md
        (the pairing table, whose "none" rows this spec fills);
        docs/specs/0553-one-convention-for-the-command-lines-and-the-server.md
        (C8: the server's names, defaults and errors; N4: this step);
        docs/specs/0554-mcp-database-catalog-and-roots.md (paths under
        the roots, loud errors)

## Background

The server answers four questions about bytes: which type, the decoded
fields, a type's structure, the findings. Everything else an agent wants
from the tools goes through a shell: what protoscan finds in a file,
the state of a seriation store, what `settle` would do. An agent with a
shell can do that. An agent without one cannot. An agent with one can't
be held to the operator's roots.

0552's pairing table lists the command forms with no server tool. 0553
settled the names, so new tools can take them. This is step 4's first
half; the manual is the second.

## Goals

- **G1.** Every command that only reads has a server tool: protoscan,
  `prototext score` and `is-canonical`, and the seriation store's
  read-only commands.
- **G2.** Every seriation command with a dry run has a server tool that
  is that dry run, and nothing else: an agent sees what `settle`,
  `prune` or `lineage set` would do, and the operator runs it.
- **G3.** The server stays read-only, as an invariant with a test: no
  tool changes a file or a store.
- **G4.** Results are data, not the command line's text: an agent reads
  fields, never parses lines.

## Non-goals

- **N1.** Writing: `encode`, protoback, `instantiate`, `extract`, `add`,
  `import`, and any store command without its dry run (0543 N4).
- **N2.** protoback's `--dry-run`. It still reads and builds every
  input, for minutes on a large corpus, to skip only the `.proto`
  writes; it plans nothing an agent could act on.
- **N3.** The generic `git seriate` front end. The server opens stores
  with git-seriate-fdp's kit only (D1).
- **N4.** `roots`' directories. The tool gives the order and counts
  (S6) and writes nothing.
- **N5.** A store named in the catalog. The catalog names databases
  (0554); a store is a path under the roots.
- **N6.** The settle research options (`--phase`, `--highs-*`,
  `--start`, `--separate-producers`). They are for measuring the sort,
  not for using it.

## Decisions to approve

- **D1. One front end, git-seriate-fdp** (approved 2026-12-10). A store does not record which
  front end wrote it, and the generic kit renders items as they are.
  The server is about descriptors, so it uses git-seriate-fdp's kit;
  the store's `seriate.fdpSchema` is read as the command line reads it.
- **D2. The store tools are opt-in** (approved 2026-12-10). The server lists 7 tools today.
  This adds 18, and a client loads every schema into the model's
  context on each session. The 14 store tools are listed only when the
  operator passes `--stores`. `scan`, `score_type`, `is_canonical` and
  `hints` are listed always.
- **D3. A second engine thread for the long tools** (approved 2026-12-10). `protoscan
  --inflate` took 3 min 38 s on a 390 MB binary (0547 N1), and a
  `settle` dry run takes from seconds to minutes. On the one engine
  thread, either would fail at the 10 s deadline and hold every `decode`
  behind it. `scan`, `hints` and the store tools run on their own
  thread, one call at a time, under `--long-deadline SECONDS` (default
  300). `decode`, `guess_type`, `show_type`, `findings` and
  `address_range` stay on the databases' thread, under `--deadline`.
- **D5. A dry run signs nothing** (approved 2026-12-10). `settle`,
  `forget` and `compact` build their commits in an in-memory object
  store under `--dry-run`, and signed them when the store signs: on an
  encrypted key no agent holds, a dry run asked a passphrase on the
  terminal, and a store tool would hang on a prompt no one sees. No
  output shows those commits' ids, so signing them served nothing. A
  dry run's signer is now none (`Signer::for_run`). The real run still
  fails at its first signature when the key can't be used, before
  anything is written.
- **D4. Names** (approved 2026-12-10). A store tool is `store_` and the command's name in
  snake_case: `store_settle`, `store_lineage_set`. prototext's `score`
  becomes `score_type`, which says what it scores. `is_canonical`,
  `scan` and `hints` keep their names.

## Specification

### The tools

- **S1. `scan`** (protoscan): `path` (a whole file under the roots) or
  `hex`/`base64`; `inflate` (default false); `max_member`, `max_total`
  (protoscan's defaults, in MiB); `limit` (default 500), `cursor`.
  - Each descriptor found: `name` (its file name, empty when it has
    none) and `place`, `FILE@ORIGIN` as `--origin` prints the origin, the
    path as given: every tool takes it back as a blob.
  - `found` counts them all. With `inflate`, `members` gives the closing
    line's counts, and `skipped` each place and reason.
  - The walk and the counts are fdp-scan's, shared with protoscan
    (`fdp_scan::Members`), so the two can't drift.
- **S2. `score_type`** (`prototext score`): the blob as in `decode`,
  `type`, `expand_any` and `packing_penalty` (default true, as the
  command line's `--no-*` flags), `db`. The score and its counters, or
  `vetoed`.
- **S3. `is_canonical`**: the blob as in `decode`, `type`, `db`.
  `canonical` (true or false) and each kind of anomaly with its count,
  in the command line's words. The type is the one given, else a clear
  guess, else none, as the command line chooses. A bad `type` is an
  error (`isError`), as 0553 fixed it for the command line.
- **S4. `hints`** (`git seriate-fdp hints`): `paths`, under the roots.
  `files`, one object per file: the fields of its JSON line, `file` the
  path as given.
- **S5. The store tools that read:**
  - `store_list` (`record_only`): the identities;
  - `store_lineage_list` (`lineage`): the statements;
  - `store_score` (`into`, `lineage`, `identities`, `comparator`,
    `window`): per order, the scores `score` prints, and `version_pairs`;
  - `store_retention`: every verdict as `--states` gives it, one object
    each, with the summary. `--keeps-as` and `--all` are left out: they
    shape lines for `lineage set --from -`, which the verdicts give;
  - `store_advise` (`into`, `lineages`, `check_dir`, `report`): the JSON
    of `advise --json` as `advice`, and `undecided` for its exit 1. With
    `check_dir`, `stale` and `--check`'s lines instead.
- **S6. `store_roots`:** `into`, `lineages`. The order of the lineages
  combined, those left out, and each tip's number of files. No
  directory is written (N4).
- **S7. The dry runs:** `store_settle`, `store_forget`, `store_prune`,
  `store_accept`, `store_compact`, `store_lineage_set`,
  `store_lineage_unset`, `store_migrate`. `drop` has no tool: it is
  `prune`'s former name. `accept` takes identities or globs, not
  `--from`'s file; `lineage set` takes a lineage and identities.
  `accept`'s choice and record moved from the command line's module to
  `git_seriate::commands::accept`, which both call.
  - Each takes its command's arguments, named by the dictionary in
    snake_case (0553 C8), except those that write a file (`*_out`) and
    the research options (N6). There is no `dry_run` parameter: every
    call is one.
  - Each result gives the outcome's main fields as data (identities,
    orders, counts, refs) and `"dry_run": true`. Where the command line
    reports more (the sort's phases, the backup set), `lines` adds its
    report, so that no internal type needs a schema. `store_settle`
    gives, per lineage, the order `--order-out` would have written.
  - A dry run that would be refused (a bare `prune`, a `lineage set`
    naming two lineages) is an error, as on the command line.
- **S8. `store`**, in every store tool: a path under the roots, as every
  path (0554: canonical, then compared with the roots; a relative path
  joined to the first root). An error names the value, the absolute
  path and the root. A path that is not a store, or a store in the
  former layout, is an error that says so.

### Shared rules

- **S9.** `scan` and `hints` read a file of any size: `--max-blob` bounds
  the bytes a call decodes, and these read executables, which are larger.
  Their time is bounded by `--long-deadline`, their results by
  `--max-result`.
- **S10.** Defaults in the schema's `default` (0553 C8). `scan` pages
  with `limit` and `cursor`; every other result over `--max-result` has
  its longest lists cut, each saying how many it left out, as today.
- **S11.** `about` gains `stores` (true when `--stores` is given),
  `deadline` and `long_deadline`.
- **S12.** `--stores` and `--long-deadline` in the server's help and
  its inventory. The pairing table in the glossary loses its "none" rows
  for these commands.

### The invariant

- **S13.** `docs/invariants/0006-a-dry-run-writes-nothing.md`: no
  command's `--dry-run` and no server tool changes a store's refs,
  objects, configuration or any file under it. Held by two tests on a
  store the tests build: every store tool, then every `git seriate-fdp`
  command with `--dry-run`, each followed by a byte-for-byte comparison
  of the store's directory.

## Test plan

1. Each new tool: one call that answers, one that fails, checking the
   error names what was given (`prototools-mcp/tests/server.rs`).
2. `scan` against fdp-scan's walk, which protoscan runs, on the same
   file: the same places; with `inflate`, inside a gzip member, and the
   place fed back to `decode`; over `--max-blob`; paged with a cursor.
3. `score_type` against `guess_type`'s score for the same type;
   `is_canonical` on a canonical blob and on one with an overhanging
   varint.
4. Each store tool on a store built by the tests: the identities,
   statements, verdicts, orders and moves expected. The server's tests
   can't run the command line (another package's binary), so they check
   the library's outcome, which the command line renders.
5. The invariant (S13), every store tool and every `--dry-run`.
6. Without `--stores`, `tools/list` is the 11 tools; with it, 25.
7. The inventories regenerated; the handshake test lists the tools.

Not tested automatically: that a long call holds no `decode` (D3). A
test would need a call slow on every machine and fast enough for the
suite; the separation is structural (two threads, two channels), and
was checked by hand (Measured outcome).

## Measured outcome

- **`tools/list`** (D2), bytes of JSON: 11,804 for the 7 tools before;
  17,751 for the 11 listed by default (+50 %); 27,882 for the 25 with
  `--stores`. The store tools are 10,131 bytes a session spends only
  when the operator asks for them.
- **D3, by hand:** a `scan` with `inflate` of a 64 MiB random file sent,
  then a `guess_type`: the `guess_type` answered at 0.00 s, the scan at
  0.16 s.
- **Tests:** 32 in the server's suite, the 6 new ones included; the
  dry-run invariant on 9 command lines, on a plain store and on one set
  to sign with a key that isn't there (D5). With D5 undone, the second
  fails. The suites of git-seriate,
  git-seriate-fdp, protoscan, prototext and fdp-scan pass unchanged.
