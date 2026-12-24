<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# Changelog

## Unreleased

The corpus-lab branch, merged into `main`: git-seriate's work on
sorting extracted descriptors (specs 0492 to 0519). What changes for a
user of `main`:

### Changed

- `scripts/check --nix`, the check before every push, also builds the
  two demo shells, grehack2026's and grpconf2026's, in the quick world
  (`nix-build -A demo-shells-quick`, spec 0565): a change that breaks a
  demo now stops the push. Their locks, which had fallen behind
  `workspace-hack`, are refreshed.

- The server serves the operator's pages beside its guide (spec 0564):
  `--guide-dir DIR` (repeatable; `PROTOTOOLS_GUIDE_DIR`), every `*.md` in
  DIR a page. `guide` lists them after the server's, `source:
  "operator"`; they are read by section and link, and are resources, as
  the server's pages are; the instructions name them, and `about` lists
  the directories. A page that can't be read, isn't UTF-8, is over 256
  KiB or takes a name already taken stops the server at start; an empty
  directory or a broken `guide:` link warns.

- `--inflate` reads Python modules (spec 0563): a zip member named
  `*.py` is read for its string literals, without running anything,
  and a descriptor that is one literal's whole value is found, through
  a new layer, `py` (`wheel.whl@zip@N!pkg/x_pb2.py!py!0..290`). That is
  where protoc's `_pb2.py` keeps each file's descriptor, so wheels now
  give their schemas. protoscan's closing line adds `, python N` when
  some module was read; the server's `scan` counts `python`. With
  `git seriate-fdp extract --inflate`, a wheel's snapshot holds more
  descriptors than before.

- prototools-mcp's entry templates and the operator's page (spec 0558):
  the package installs `share/doc/prototools-mcp/`, holding
  `installing-the-server.md` and the server's entry in three forms,
  with no path in it: `prototools-mcp.json` (strict JSON, for a client
  that refuses comments), `.jsonc` and `.toml`, the last two with six
  variants commented out (a catalog, one database, the store tools,
  several roots, an absolute root, the environment). No installer: a
  client's own command, or a paste, adds the entry.

- The server serves the agents' guide (spec 0562): a new tool, `guide`,
  lists the manual's pages for agents (`agents`, `recipes`, `concepts`,
  `glossary`) and their sections, and returns a page or a section, cut
  with a `cursor` past the result limit. The same pages are MCP
  resources, `prototools-mcp://guide/NAME`, and the server's
  instructions start by pointing at `guide`. `tools/list` grows by one
  tool; the pages are embedded, at the server's revision.

- The agents' guide completes what a downstream guide had and ours
  lacked (spec 0561): recipes 7 to 9 in `docs/manual/recipes.md`
  (narrowing a guess further, `findings` on a message with unknown
  parts, one database against another), several copies of one schema
  in recipe 2 (with a new fixture, `twocopies`), the disassembler's
  traps in recipe 1, and five more pitfalls in `agents.md`. `ci` checks
  the links between the manual's pages and their anchors
  (`manual-links`).

- What protoscan and `git seriate-fdp` print from a scanned file is
  printable ASCII (spec 0560): a member's name in a place, an input's
  label, a descriptor's name are percent-encoded (RFC 3986), every byte
  outside printable ASCII and `%`, `!`, `;` as `%XX`. A garbage name
  with a line break no longer splits a `skipped` line. A name beyond
  ASCII is written encoded (`é.pb` is `%C3%A9.pb`); places written
  before read back as they did. Bytes that start like a zip header but
  name a compression method the format doesn't define are no member,
  and are no longer reported as skipped.

- What the manual found (spec 0557):
  - The sort adds no edge between two instances of the same version.
    Its orders are unchanged (proven, and checked on 18 generated
    corpora against the previous build); every edge score it reports,
    in `settle --stats` and `score`, rises by the number of such pairs
    within the window, so that 0 is the optimum. On a generated
    150-snapshot corpus, 45,426 of its 67,629 edges were such pairs'.
  - `settle` and `forget` count as `kept` every commit left as it was,
    those below the rewrite included: forgetting the second of three
    snapshots says "kept 1", not "kept 0". `store_settle`'s `kept` too.
  - `protolens export` and `:extract`, in text, end with a newline.
  - `git seriate-fdp hints` runs outside a repository.
  - The server's `findings` sweeps when its guess is refused, with no
    type at the root, as `protolens findings` does; the result keeps the
    verdict.
  - `retention`'s summary cites no spec; `prototext decode --raw`'s help
    names `--db`.

- `git seriate settle`, `forget` and `compact` with `--dry-run` sign
  nothing (spec 0555 D5). Their commits stay in memory and no output
  shows their ids; on a store set to sign with an encrypted key, a dry
  run no longer asks the passphrase. A key that can't be used fails the
  real run, as before, before anything is written.

- git-seriate: the default comparator for descriptors is the element
  comparator (spec 0513), on measurements. A sort can give a different
  order than before; `--comparator text` gives the former comparator.
- Build: seriation links HiGHS always (spec 0516 S13), found by
  pkg-config, its headers read by bindgen with libclang. A downstream
  build with its own recipe must provide `highs`, `pkg-config` and
  bindgen's hook (nixpkgs' `rustPlatform.bindgenHook`); `default.nix`
  and the dev shell do.
- Build: pyo3 0.29.3 and pyo3-stub-gen 0.23.3 in the lock (patch
  releases, no manifest change), so that a downstream lock resolving the
  latest ones agrees with ours: pyo3 allows one version per build.
- Build: `consumer-features` names the features a consumer built on our
  workspace needs on crates we use (spec 0526 S5), folded into
  `workspace-hack`, so our binaries carry them: `criterion`
  (`html_reports`), `flate2`'s default features (`miniz_oxide` compiled;
  `zlib-rs` stays the backend), `gix` (`blob-diff`, `sha1`),
  `gix-diff` (`blob`), `gix-pack` (`object-cache-dynamic`), `gix-packetline`
  (`blocking-io`), `gix-tempfile`, `log` (`std`), `once_cell`, `rand`
  (`small_rng`), `rand_chacha`, `sha1` (`compress`, `oid`), `tar`,
  `zlib-rs` (`std`). The lock gains 19 crates (gix's index, worktree and
  filter crates, `imara-diff`, `miniz_oxide`, `xattr`, …). No tool's
  behavior changes.
- git-seriate: the containment and highs phases ask the comparator once
  per pair of versions of a file, not once per pair of snapshots holding
  them (spec 0539). Output unchanged, byte for byte; a highs sort of 897
  snapshots, 15.1 million pairs compared, takes 23 s instead of 523 s.
- seriation: the `Comparator` contract is tighter (spec 0539 S3): an
  answer may depend on the two versions' bytes and the file, not on the
  order of calls nor on what was compared before. No action for a
  comparator that answers from the bytes. A debug build asks again on
  the first reuse of each answer and panics if it differs.
- git-seriate: `settle --stats` ends with a line per comparing phase,
  `pairs of versions compared, phase …: N, for M pair(s) of files of
  different versions`; `PhaseReport::version_pairs` and
  `Scores::version_pairs` give N as data (spec 0539 S5). No other line
  moves.
- All CLIs (prototext, protoscan, protoback, protolens, git-seriate,
  git-seriate-fdp): a closed stdout (`… | head`) ends the run quietly
  with exit 0, where they printed `writing stdout: Broken pipe` and
  exited 1, or panicked (spec 0540 S4). Every write to stdout goes
  through `prototools_complete::stdout::Stdout` and its `out!`/`outln!`.
- prototext: `--descriptor-set`, `-o/--output`, `-O/--output-root`,
  `-I/--input-root` and `-q/--quiet` are accepted after the subcommand
  too (spec 0540 S5): the help's `prototext encode foo.txtpb -o foo.pb`
  now works. protolens: every top-level option but `--load-overrides`,
  likewise.
- protoback `--schema-db-out X.desc`: the stub directory `X/` is made
  before any work, and a failure names it (`X/: exists and is not a
  directory`); the database is written graph, index, then `X.desc` last,
  each failure naming its file (spec 0540 S1, S2). prototext names the
  graph it looked for (`no X/hopcroft.rkyv`) (S3).
- Build: dependencies raised for their security advisories, in the
  root lock and the two demo locks (`demo/bobapp`,
  `grehack2026/game`): gix 0.76 -> 0.91 and its crates (gix-diff 0.56
  -> 0.71, gix-pack 0.63 -> 0.78, gix-packetline 0.20 -> 0.24,
  gix-tempfile 20 -> 27; gix no longer has `tree-editor`, and `sha1`
  is named instead), ssh-key 0.6.7 -> 0.7.1 (drops rsa 0.9;
  curve25519-dalek 4 -> 5, crypto-bigint 0.5 -> 0.7), ruzstd 0.8 ->
  0.9, rustls 0.23.49, rustls-webpki 0.103.17, h2 0.4.21, tokio
  1.54.2, pulldown-cmark 0.13.6, serde_json 1.0.157, rkyv 0.8.18,
  memmap2 0.9.12, anyhow 1.0.105, rustix 1.1.6. faster-hex 2.1 and
  gix-hash 0.29 leave heapless 0.8. No tool's behavior changes.

### Changed, needing action

- One convention for the command lines and the server (spec 0553).
  These change what happens:
  - `-o -` writes to stdout, never a file named `-`: prototext
    `decode` and `encode`; protolens `export`, `script` and `findings`;
    `protoback --report-out -` (F21).
  - Exit codes. 0 success, a closed stdout included; 1 a failure; 2 a
    usage error; 3 a warning a policy turned into the failure.
    Predicates (`prototext is-canonical`, `git seriate-fdp advise`,
    `advise --check`) answer 0 or 1, and 2 for any error.
    - Errors that were not usage errors now exit 1, not 2: protoscan
      on a file it can't read; protoback on a profile that fails to
      load or a report it can't remove; `protoback instantiate` on a
      missing database (F23).
    - `prototext is-canonical`: a bad `--type`, a database or stdin
      error exits 2, not 1 (F24).
    - `prototext decode --strict`: 3, not 1 (F25).
    - `git seriate-fdp advise`: an error exits 2; its 1 is now only its
      answer (F27).
  - protoback: an input named on the command line and not found fails
    the run, exit 1, the others still written (F26). A missing import
    is unchanged: warning W5, exit 0.
  - `protoback --fail-on W5` fails on a missing dependency, exit 3, as
    its help says. Before, only `--fail-on W1` did (F53).
  - `git seriate settle`: with one of `--order-out`,
    `--highs-arrows-out`, `--highs-verdicts-out` as `-`, settle's own
    lines go to stderr; two of them as `-` are refused (F29).
  - A write to stdout failing for a reason other than a closed reader
    (a full disk) exits 1 with the error, not a panic, 101 (F31).
  - protoscan `--out-dir` (formerly `--proto-out`) still lists names on
    stdout, with a deprecation line: the listing stops in files mode at
    1.0. `--origins-out FILE` opts in now (F48).
  - Under `-q`, protoback's warnings are in `--report-out` only, except
    those `--fail-on` turns into the failure, which are printed (C2).
- New spellings (spec 0553 C2). Each old one is still accepted until
  1.0 and prints one line, `TOOL: deprecated: OLD: use NEW`, which `-q`
  doesn't hide. Old and new together are a usage error, 2. In protoback,
  they are recorded as W18 in `--report-out` but don't count toward
  `--fail-on W18` before 1.0: an unchanged command line keeps its exit
  status.
  - The database: `-d, --db` (was `--descriptor-set`, `--descriptor`)
    in prototext, protolens, `protoback instantiate` and the server;
    the server's tools take `db` (was `descriptor_set`). The
    environment variable is `PROTOTOOLS_DB`; `PROTOTEXT_DESCRIPTOR_SET`
    is still read, silently, when it is unset.
  - An output directory: `-O, --out-dir` (was `--output-root` in
    prototext and `instantiate`, `--proto-out` in protoback and
    protoscan, `--out` in `git seriate roots` and `seriate-fdp advise`).
  - prototext `--in-dir` (was `-I, --input-root`); protoback
    `-I, --import-root` (was `--desc-root`); protolens
    `-I, --import-root` (was `--proto-root`).
  - protoback: `-f, --filter-config` (was `-C`); `--include`,
    `--exclude` (were `-s, --seed`, `-p, --prune`);
    `--descriptor-proto` (was `--descriptor`). `instantiate`:
    `--rng-seed` (was `--seed`).
  - `git seriate-fdp extract --from` (was `--files-from`); `advise
    --report-out` (was `--report`). The server's `show_type` takes
    `type` (was `name`).
  - protolens takes its subcommand first: `protolens export BLOB PATH`.
    The old order, `protolens BLOB export PATH`, still works, with a
    deprecation line.

- Findings (protolens `findings`, the server's `findings`): the nodes
  under a node with no type, such as an extension the database doesn't
  know, are no longer swept (spec 0551 S1-S4). The untyped node's
  finding counts them as `collapsed: N`, and the result (the summary
  line, in protolens) gives the total `collapsed`. `field` on that node
  expands it one level; `expand_unknown` (`--expand-unknown`) sweeps
  everything, as before. Counts of findings and `swept` change.

- protoscan `--inflate` reads zstd frames too (spec 0548 S10), and its
  closing line counts them: `members read: zip N, gzip N, zstd N, class
  N; skipped: N` (the line of spec 0547 gains `zstd N`). A descriptor in
  a zstd frame is reported inside it (`zstd@N!0..12`), not also in the
  clear, where zstd often leaves its literals.
- Build: the lock gains `ruzstd`, `twox-hash`, `brotli-decompressor`,
  `alloc-no-stdlib` and `alloc-stdlib` (spec 0548 S12), and a new
  workspace crate, `prototools-members`. Nothing locked moved;
  `workspace-hack` is unchanged. A consumer built on our layers rebuilds
  its dependencies once.
- fdp-scan: `Origin`, `Layer` and `MemberKind` are prototools-members'
  (re-exported, same names); `MemberKind` gains `Zstd`, `Brotli` and
  `Snappy`, so an exhaustive `match` on it must handle them.

- prototools-mcp: a relative path in a call (a blob's `path`,
  `descriptor_set`, address_range's `path`) is relative to the server's
  first `--root`, no longer to its working directory, which the MCP
  client chooses (spec 0547 S1). An error on a relative path names the
  root it was taken against. `--descriptor-set` and `--root` themselves
  stay relative to the working directory.
- protoscan `--inflate` ends with one line on stderr, `protoscan: members
  read: zip N, gzip N, class N; skipped: N` (or `members read: none`), so
  that finding no member is told from finding nothing in them (spec 0547
  S11). A script comparing stderr must allow it.
- Build: `prototools-mcp` is a workspace member (spec 0543 S1), so
  rmcp, tokio and 31 other crates are in the lock and in our dependency
  layer, and `workspace-hack` unifies the features rmcp asks for: serde
  and serde_json `rc` and `alloc`, indexmap `serde`, mio `net`, typenum
  `const-generics`. A consumer built on our layers rebuilds them; one
  with its own lock resolving these crates must allow those features.
  No package already in the lock changes version (`futures` stays at
  0.3.32).
- Build: `prototools-mcp` depends on `git-seriate`, `git-seriate-fdp`,
  `gix` and `prototext-upb` (spec 0555), so it is published last, after
  the seriation crates (`scripts/publishable-crates`), and a build of the
  server compiles git-seriate and gix. No package enters the lock;
  `workspace-hack`, refreshed, no longer pins `percent-encoding`.

- git-seriate-fdp `advise` (spec 0541): `fixups.yaml` never moves a file
  into one it prunes. Groups are decided newest first, backward moves
  after forward ones; a forward move into a file then moved backward
  goes on to that file's older holder, saying so. Equally new files with
  the same definitions are no longer a tie: the shortest path is kept,
  the others move onto it (section "Identical files under several
  paths"). `--report` reads W3 and puts it under its tie. Run `advise
  --out` again: `--check` reports the fixups stale.

- git-seriate: a bare `prune` (or `drop`) is refused, deleting nothing
  (spec 0538): say `--glob PATTERN`, or `--all` for what a bare `prune`
  deleted, every snapshot of the store, held by a history or not. A script
  running a bare `prune` must add `--all`.

### Added

- The manual's recipes and pitfalls for agents (spec 0559):
  `docs/manual/recipes.md`, six questions each answered by a sequence of
  the server's calls (from a disassembler's address to a message, into a
  compressed member, past a refused guess, into one field, past a cut
  result, what a verdict is worth), and a pitfalls section in
  `agents.md`. Two new fixtures, a real ELF file and a zip, let the
  manual run `address_range` and `scan` with `inflate`.
- The manual (spec 0556), in `docs/manual/`: an index, the concepts,
  a guide of three tutorials (from a program to a decoded message; the
  history of a schema from many builds; the server), a chapter for
  agents, and a reference page per tool, with pages on exit codes and
  environment variables.
  - Every command the guide shows runs in `ci` (`manual-examples`),
    its output compared; and every command and server tool is run by an
    example, or named with a reason.
  - Each tool's reference page and its man page are made from one
    source: its parser, and its extras, `<crate>/man/<page>.md`, whose
    examples the tool's test parses. A test fails when a page is stale.
  - The man pages are read back by `mandoc -T lint` in `ci`. Their title
    line gives no date, so that a build gives the same bytes, and
    `prototools VERSION` as the source.
  - prototools-mcp gets a man page (`PROTOTOOLS_MCP_GEN_MAN`), installed
    with its package.
  - The server's schema describes `blob`, an address's `vaddr` and
    `len`, and every store tool's `store`, which had no description; the
    reference test fails on a parameter with none.
- The server's read-only parity (spec 0555):
  - four tools, always listed: `scan` (protoscan: each descriptor's
    name and its place, `FILE@ORIGIN`, which every tool takes back;
    `inflate` looks into members), `score_type` (`prototext score`),
    `is_canonical` (`prototext is-canonical`) and `hints` (`git
    seriate-fdp hints`);
  - with `--stores`, 14 store tools on a seriation store under the
    roots, opened with git-seriate-fdp's kit: `store_list`,
    `store_lineage_list`, `store_score`, `store_retention`,
    `store_advise`, `store_roots` (the order only, no directory), and
    the dry runs `store_settle`, `store_forget`, `store_prune`,
    `store_accept`, `store_compact`, `store_lineage_set`,
    `store_lineage_unset`, `store_migrate`. Every call of these is a
    dry run; none takes `dry_run`;
  - `scan`, `hints` and the store tools run on a thread of their own,
    under `--long-deadline SECONDS` (default 300), so that none holds
    the other tools' calls past their `--deadline`. They read files of
    any size: `--max-blob` bounds what a call decodes;
  - `about` gives `stores`, `deadline` and `long_deadline`.
- Invariant 0006: a dry run writes nothing, and no server tool does.
  Every `git seriate-fdp` command with `--dry-run`, and every store
  tool, is run on a test store, compared byte for byte after each.
- Library: `git_seriate::commands::accept` (and `Accepting`,
  `AcceptOutcome`, `accept_pairs`), which the command line now calls;
  `git_seriate::cli::parse_window`; `git_seriate_fdp::retention::State::
  word`; `fdp_scan::Members`, the members a walk read and skipped,
  which protoscan's closing line now prints;
  `prototext::is_canonical::FileReport::kinds`.
- A catalog of databases, and how the server chooses one (spec 0554):
  - `prototools-mcp --catalog FILE` (or `PROTOTOOLS_CATALOG`): a TOML
    file of `[db.NAME]` tables with a `path`, relative to the file, and
    a one-line `description`. Each entry is checked at start-up, and a
    missing one is listed with the reason.
  - A call's `db`, the new `use_db` tool and `--db` take a catalog name
    or a path. `use_db` sets the session's database, which the
    operator's `--db` seeds. With a catalog and neither, a call without
    `db` fails, listing the catalog. With no catalog and no `--db`, the
    built-in types answer, as before.
  - The new `about` tool shows the roots, the catalog with each entry's
    status, the session's database and where it came from, and the
    version.
  - A database is checked and loaded when chosen. An error names the
    value given, the absolute path and the root it was resolved
    against, and so does the error for any relative path a call names.
    Every result's `database` says `graph` and its `catalog_name`.
  - Every command line's `-d NAME` reads `PROTOTOOLS_CATALOG`'s
    entries. A name that is also a file is a usage error, 2, and a
    missing entry exits 1. `./NAME` is always the path. Completion
    offers the names in prototext and protolens.

- Command lines (spec 0553):
  - `-` reads stdin wherever a file is read: protoscan, prototext,
    protolens' subcommands, `seriate-fdp hints`, `score --from`, `settle
    --start` (F22).
  - `protoback --db-out DIR` writes the database inside DIR: `db.desc`,
    `hopcroft.rkyv`, `index.rkyv`, `proto/`. `--db DIR` reads it in
    every tool (F15).
  - protoscan `--out-dir` writes an index, `origins.tsv` (or
    `--origins-out FILE`): name, origin and file written, per
    descriptor found (F47).
  - `-q` in protoscan, protolens and git-seriate; `-v` and `--chdir`
    in git-seriate; `-j` in protoback (F8, F10, F11, F50).
  - `protoback instantiate` is a subcommand of protoback's parser:
    listed in the help, `protoback help instantiate`, completion (F2).
  - Help: `-h` fits 40 lines, `--help` says the rest, no spec numbers,
    no former tool name, every positional described, every example
    tested (F17 to F19, F33 to F43).
  - The server states its defaults in its schemas and its error rules
    in its instructions (F44 to F46).
  - Every command line and the server's tools are inventoried under
    `docs/manual/inventory/`, held to the parsers by tests (spec 0552).

- `prototext decode --field PATH` and `protolens export --field PATH`
  (spec 0551 S6): one field by its path of field numbers (`3[2]/1`), as
  the server's `decode` and `findings` take it. prototext prints what
  `FILE@START..END --type T` prints for the field's payload and type (no
  schema for an untyped field); protolens exports the node its
  positional path names.
- prototools-mcp `show_type`: beyond the first level, referenced types
  are listed by name, kind, file and field count, not in full (spec 0551
  S7). Its description says the extensions listed are those the
  database knows.
- The candidates error names the database: `no candidate type matches
  GLOB in DATABASE` (spec 0551 S9).

- Candidates by name (spec 0548 S1-S4): `--candidates GLOB` (a type's
  full name, `foo.bar.*`) and `--candidate-files GLOB` (its file,
  `foo/*.proto`), repeatable, in `prototext list-schemas` and `decode`'s
  inference, and in protolens (inference and `findings`); `candidates`
  and `candidate_files` in the server's `guess_type`, `decode` and
  `findings`. The types left out are not scored. A verdict is one among
  the candidates; list-schemas and the server's results say so
  (`candidates:`, `restricted_to`).
- Origins read back (spec 0548 S8-S11): every place `protoscan --origin`
  prints is an input of prototext, protolens and the server, as
  `FILE@ORIGIN`: `FILE@gzip@16!0..12`, `FILE@zip@7!a.jar!class!0..40`, or
  `FILE@gzip@16` for the whole member. New layers, read where an origin
  names them: `zstd@N`, `brotli@N`, `snappy@N` (raw Snappy). The server's
  `payload` places inside a member are chains too, and feed back.
- prototext-pyo3: `decode_fields(data, schema=None, field=None)` (spec
  0548 S5-S7), a decode's fields as Python values (`int` of any size,
  `bytes`, `str`, an enum as `{number, name}`), with their paths and
  offsets, unbounded: what the server's `decode` lists, for scripts that
  parsed prototext's text.
- prototools-members (library): the members' formats (zip, gzip, zstd,
  brotli, Snappy, class strings) and their origins, shared by fdp-scan's
  walk and the tools that read origins back.

- prototools-mcp `findings` and `protolens findings`: `min_len` and
  `max_len` (`--min-len`, `--max-len`) sweep only the nodes whose payload
  is that large, so that `max_nodes` goes to them; `kind` (`--kind`)
  lists only mismatches or ties, every node still scored (spec 0547).
- prototools-mcp `address_range`: `ranges`, many `{vaddr, len}` in one
  call, the file read once, a failing entry reported in its place (spec
  0547 S8). Its description says that RELR-relocated pointers convert as
  they are on disk, and RELA slots are zero.
- Build: consumer-features: the first consumer's fragment gains
  `tracing-core`'s default features (spec 0530), which rmcp's arrival
  made a crate we lock; our lock gains `valuable` 0.1.1, `tracing-core`'s
  edge to it. Our layers rebuild `tracing-core` and what is above it.
- Build: `consumerLock` writes the consumer's lock in cargo's order (two
  versions of a crate, `0.9.6` before `0.10.3`), and keeps an edge the
  consumer's features give one of our packages, reporting it as a feature
  our build lacks, to send us as a fragment (spec 0546, 0530 S2). It used
  to fail its own `--locked` check on both.
- Build: the lock only grows (spec 0545, invariant 0005). The preflight
  (`scripts/check`, every mode) runs `scripts/lock-guard`: a change to
  `Cargo.lock` may add packages, or edges to a package, but every package
  the last commit locks from a registry or git keeps its version, source
  and edges. A move fails, named, with how to pin it back; a bump decided
  with consumers (spec 0533) passes with `scripts/check
  --allow-lock-moves`, and is named in its commit and here.
- prototools-mcp: an MCP server for agents (spec 0543), over stdio, on
  our libraries. Five tools, each returning bounded JSON that names the
  database that answered:
  - `guess_type`: candidates with their counters, and a verdict (clear,
    ambiguous with how many tie, none) with the winner's margin;
  - `decode`: the fields in document order, with paths of field numbers
    (`3[2]/1`), names, types, offsets and values; a `bytes` value's place
    as `FILE@START..END`; depth and field budgets, and a cursor;
  - `show_type`: a type's fields or values, nested types, extensions and
    the types it uses; a short name is resolved;
  - `address_range`: an ELF virtual address and length to the file bytes
    holding them, as `FILE@START..END`;
  - `findings`: protolens' Findings view without a terminal (below).

  `--descriptor-set` (or `PROTOTEXT_DESCRIPTOR_SET`), and a per-call
  `descriptor_set`; `--root DIR` (files outside are refused),
  `--max-blob`, `--max-result`, `--deadline`. Built on rmcp, the Rust MCP
  SDK, and tokio.
- protolens: `BLOB findings`, the TUI's Findings view without a terminal
  (spec 0543 S16): every length-delimited node or group another type fits
  better (mismatch) or as well (tie), one JSON line each, with its path
  in field numbers, its bytes as `FILE@START..END`, the best types and
  their score; then a summary line. `--field PATH`, `--max-nodes N`.
- prototools-findings (library): what defines a finding, shared by
  protolens' heat cues, `protolens findings` and `prototools-mcp`. The
  TUI's cues are unchanged.
- fdp-scan: `elf`, an ELF reader (spec 0543 S7): virtual addresses to file
  offsets through the loadable segments, and back to a section and
  address. ELF32 and ELF64, both byte orders; only the headers and
  tables are read.
- prototext (library): `rank_types` and `judge_ranking`, `infer_type`'s
  ranking and verdict apart; `install_loaders` is public.
  prototext-schema: `LazyPool::load_extensions_of`, `file_count`.
- integrations/ida: IDA Pro 9.5 for Nix (spec 0544), from the installer
  you add to the store (IDA is not provided): `ida-pro`, `idalib-python`
  (Python with idalib), two MCP servers for IDA, headless (`idalib-mcp`,
  the community `ida-pro-mcp`, the default; `hexrays-ida-mcp`, Hex-Rays'
  official one), and nixpkgs' `ida-free`. `nix-build integrations/ida -A
  NAME`. CI only evaluates them; a user with an IDA Pro license builds and
  smoke-tests each change.
- prototext, protolens: a blob can be a byte range of a file,
  `FILE@START..END`, as `protoscan --origin` prints it: END exclusive,
  decimal or `0x` hexadecimal (spec 0542). prototext's `decode`,
  `score`, `list-schemas` and `is-canonical` accept it, and so does
  protolens' `BLOB`. Only the range is read.
  - Offsets inside the blob stay relative to the range. `decode` gives
    the range once, as a `# Range: FILE@START..END` comment (in every
    form, `--no-annotations` included); `list-schemas` and `score` give
    it in `path:`; protolens gives it in its title.
  - Refused: a range on a glob or a directory, with `--in-place`, or on
    `encode`'s input. A range past the end of the file is an error giving
    both sizes. A mistyped range on an existing file says it is not a
    range.
  - With `-O`, the output is named after the argument
    (`ROOT/a.bin@50..69`). protolens' script for a range is
    `FILE@START..END.script`.
  - An open end (`FILE@START..`) is refused for now.
- protolens: `export --format payload` writes a length-delimited
  field's value or a group's contents alone (spec 0542). `--format range`
  prints that payload's place as `FILE@START..END`, absolute in the file,
  for prototext or protolens to read back. Any other wire type is an
  error. `--format binary` is unchanged.
- prototools-complete: `range`, the parser and reader of
  `FILE@START..END` the CLIs share (spec 0542).

- git-seriate: `prune --dry-run` lists what would be deleted (spec 0538);
  `prune` marks each snapshot no history holds (`held by no history`: it
  cannot be rebuilt) and counts them; its help says what it selects. In
  the library, `PruneOptions::dry_run`, and `PruneOutcome::deleted` is
  rows, `PrunedRow { identity, held }`.
- git-seriate: `score`, `list`, `forget`, `prune`, `compact`, `add` and
  `import` as library functions too (spec 0537), in 0536's shape. What a
  destructive command requires is a parameter (`prune`'s `Prune::All` or
  `Prune::Glob`, `forget`'s identities and reason, `compact`'s cutoff),
  never a default. `add` takes a snapshot, checked (no absolute path, no
  empty, `.` or `..` part, no path twice), built by the caller or by
  `cli::snapshot_from_dir`; `add_to_archive` writes one to an archive with
  no repository. A meeting's refusal is `Error::MeetingRefused`, holding
  what was written before it. The command line's behavior is unchanged.
- git seriate-fdp: `retention`'s evidence for `strips` is a twin (spec
  0535): a copy at the same path elsewhere that is the same file but for
  its source-only options (the edition, other options and an explicit
  `json_name` included; `source_code_info`, a default `json_name` and the
  wire's field order not), replacing the element-equal candidate, which
  paired other versions of a file. The summary and `--states` say twin;
  the summary gains a count of the files a looser key, custom options'
  values dropped, would twin. A snapshot whose only evidence was another
  version of a file reads `unknown` where it read `strips`.
- git-seriate: `settle`, `lineage set`, `unset`, `list` and `roots` as
  library functions, `git_seriate::commands` (spec 0536): plain options
  (`#[non_exhaustive]`, `Default` being the command line's defaults), a
  typed outcome, nothing printed; `commands::render` gives the command
  line's text from an outcome. A front end calls them instead of parsing
  our output; our command line calls the same functions, its output
  unchanged. A statement's origin names its record's message from a fixed
  set (`set by a front end` for a front end's own). `settle
  --verify-canon`'s refusal carries the items as data
  (`Error::NotCanonical`).
- Nix: release consumers on our release workspace (spec 0534), under the
  same checks as quick, failing in release too. No mixed library unit
  (a library both rlib and cdylib, staticlib or dylib, which under thin
  LTO gives its whole closure another unit identity): a consumer's own is
  refused at evaluation (make it rlib-only, maturin adding the cdylib), a
  third-party one whose closure meets ours by the unit check, which now
  compares cargo's LTO modes. Ours: invariant 0004.
- Build: tree-sitter-highlight 0.26.11 vendored with `crate-type =
  ["lib"]` (upstream adds `staticlib`), patched in (spec 0534 S3): its
  closure (regex, memchr…) is no longer compiled again by maturin's
  release builds of our extensions. A consumer remakes its lock with
  `consumerLock` at its bump.
- Nix: one resolution for us and our consumers (spec 0533). `consumerLock`
  resolves a consumer's crates with our lock pinned, so its lock is ours
  plus its additions; it reports additions the pins held back, and fails at
  once, naming why, when a dependency needs one of ours to move. A new
  `jointLock` then moves as little of ours as it must (unpinning what cargo
  names, then a pin-back pass) and writes our part for us to adopt. The lock
  check compares our packages' dependency edges, the lock format and
  `[[patch.unused]]`.
- Nix: the consumer check on cargo's unit graphs (spec 0532): every unit
  of ours in a consumer's build, with its dependency closure, must equal
  ours, side, features, profile and source included; `mkConsumer` checks it
  before any build, and each maturin build's graph before maturin runs.
  Fragments are computed per side. `mkConsumer` refuses `buildInputs` ours
  lack (measured: one extra input recompiles `highs-sys` and what is above
  it). `consumer-features` gains an empty build script, so its host-side
  lines take effect; the first consumer's fragment, recomputed, adds `log`
  (`std`) and `rand` (`small_rng`) to `workspace-hack`.
- git seriate-fdp: `retention` (spec 0531): which snapshots keep options
  marked `retention = RETENTION_SOURCE`, which strip them (with their
  evidence: an element-equal copy keeping one, or the empty `features {}`
  protoc leaves), and which are unknown. Which options are source-only is
  read from every `descriptor.proto` the store holds (package
  `google.protobuf` or `proto2`) and ours. `--keeps-as LINEAGE` lists the
  snapshots that keep, for `git seriate lineage set --from -`; `--states`,
  every snapshot's state; a summary of counts goes to standard error.
- git seriate-fdp: each Go input's build info recorded in its snapshot,
  format 4 (spec 0514). Re-extracting a store extracted before is
  optional; `settle --stats` says, per lineage, how many snapshots
  record build info and how many Go snapshots lack it.
- git-seriate: `settle --phase highs` (specs 0516 to 0518), an exact
  phase that breaks the cycles of the sort's arrows at a minimum cost,
  with its options (`--highs-sources`, `--highs-arrows-out`,
  `--highs-verdicts-out`, …). Opt-in: the default phases are unchanged.
  **Experimental:** the phase's name and its options may change.
- protoback: an extension range's `declaration` and `verification`
  options are rendered when the descriptor holds them, as a set written
  with `protoc --retain_options` does (spec 0521). They were left out, or
  written as `///` comments; output for other descriptors is unchanged.
- protoback: `feature_support` (a feature field's or a feature value's
  editions) is rendered (spec 0522). It was left out without a trace,
  and a rendered feature set accepted uses its original refused.
- protoback: `--assume-feature [EDITION:]FEATURE=VALUE` (spec 0523): a
  source-only feature a descriptor lacks (`enforce_naming_style`,
  `default_symbol_visibility`), written as the caller declares, marked
  `// assumed` and reported (W38), so that a file that set it compiles
  again. Features a descriptor stores, source-only ones included, are now
  all written. `--target portable`'s naming line is marked the same way.
- Nix: crates of another repository built on our quick workspace (spec
  0526). `default.nix`, imported with `{ cargoProfile = "quick"; }`,
  exports `consumerArtifacts` (the compiled workspace), `mkConsumer` (a
  consumer's crates built on it, none of our crates compiled again, which a
  guard fails on) and `consumerLock` (the script that makes the consumer's
  lock from ours). A new unpublished crate, `consumer-features`, holds the
  features consumers need on crates we use; it has none yet.
  `scripts/check --nix --announce` roots the quick world it built against
  garbage collection.
- Nix: a consumer's Python extensions on the same layers (spec 0527):
  `mkConsumer`'s result has `passthru.mkExtension { name, steps,
  installPhase, … }`, whose steps run after the guard's build, with
  `consumerMaturin` and `consumerMaturinCheck`; `build` installs the
  consumer's cdylibs in `lib/`; the overlay adds our `workspace-hack` to
  every consumer crate, so a consumer's lock gains that entry (remake it
  with `consumerLock`).
- Cargo: `.cargo/config.toml` has new lock entries take the newest version
  our rustc can build (spec 0527 S5).
- Nix: `mkConsumer` takes `features` (`"<crate>/<feature>"`, the
  consumer's crates only) and, for clippy, `allTargets` (the consumer's
  crates alone, every target) (spec 0529).
- Nix: consumers under hakari (spec 0530). `mkConsumer` runs hakari over
  the overlay before any build (`passthru.hakariCheck`): it fails when a
  consumer turns on a feature our build never has, on a crate we lock (with
  the fragment to send us, `passthru.stubFragment`) or on a crate of ours.
  `consumer-features` is now the merge of hakari-computed fragments
  (`consumer-features/fragments/`, `scripts/consumer-features-merge`),
  never hand-written: the first consumer's fragment replaces its 14 lines
  and adds `simd-adler32` (`std`), `rand_chacha` (build) and `simdutf8`.
  The guard no longer guesses a cause.
- `scripts/check --nix`/`--release`: build limits from a budget shared
  with the other checks running, of this repository or of another
  implementing the same protocol (spec 0528): the CPUs, the load and the
  memory they leave, reserved under a lock in `~/.cache/build-budget/`;
  `--max-jobs 1 --cores <jobs>`. `--budget` prints it. Explicit limits and
  `PROTOTOOLS_MODEST=1` are kept, and reserved.

## 0.4.0 — 2026-11-25

### Added

- Nix: `default.nix` exports `protobufRelease` (`release`, `protoc`,
  `python`, `pythonPkgs`), the release of spec 0460, for a downstream
  build to take rather than re-derive. A `pythonPkgs` passed in whose
  Python protobuf is not that release's now fails evaluation, saying what
  to pass; left out, it is `protobufRelease.pythonPkgs`, as before
  (spec 0461).
- Nix: `scripts/protobuf-release-check`, a step of CI: no derivation of
  ours takes another protobuf than spec 0460's release. The Rust
  workspace, the demos and the game took nixpkgs' protobuf 34.1, so
  prototext's roundtrip tests compared against protoc 34.1; they take
  the release's protoc now. The release's Python is nixpkgs' default
  `python3` (3.13.15 at the pin, unchanged), no longer `python313` by
  name (spec 0462).
- git-seriate: commits signed in-process (spec 0463): through the SSH
  agent when it holds `user.signingKey`, else with the key file, read
  once, its passphrase asked for once (on the terminal, or through
  `SSH_ASKPASS`); `ssh-keygen` for the rest (an RSA key file among them).
  Signatures are `ssh-keygen`'s, byte for byte where the key type is
  deterministic.
- git-seriate: `settle --verify-canon`, which canonicalizes every item and
  reports each one a history commit claims canonical and isn't; `compact`
  marks the commits written before spec 0464 whose items are canonical
  (`marked` in its summary) (spec 0464).
- git-seriate: `add --tar-out FILE`, and git-seriate-fdp: `extract
  --tar-out FILE`: the snapshots as a tar of a bare repository, with no
  repository: one pack built in memory, compressed as written, the same
  archive for the same input. `store::add_to` and `store::Sink`,
  `archive::Archive`; `extract::extract_files_into` (spec 0466).
- git-seriate: `seriate.checkRendering`, and `plugins::Checked`: every
  rendering read back before it is kept (spec 0465).
- protoback: `--repair-skew`, off by default: the import of the one
  written file defining a type used is added (W33); a field whose map
  value type is in no file, or whose type no written file defines, is
  commented out (W34), and an extension whose number is in no extension
  range of its extendee (W35); a type several written files define is
  reported, not repaired (W36). Each repair commented in the file
  (spec 0469).
- reproto: a warning, W37, when the Python protobuf it imports is older
  than its own `descriptor.proto` (an inherited `PYTHONPATH`, say); and
  `--version` names that protobuf (spec 0467).
- Nix: `hakari-check`, in `ci`: `workspace-hack` is what cargo-hakari
  generates, every member depends on it, and it makes their features
  agree; `workspace-hack` regenerated. `unknown-fields-stub-check`: fails
  when types-protobuf declares `google.protobuf.unknown_fields` (spec
  0467).
- Docs: a tutorial for `git seriate` and `git seriate-fdp`
  (`docs/git-seriate/tutorial.md`), and their entry in the README.
- Nix: `git-seriate` and `git-seriate-fdp` packages, with shell
  completions (bash, zsh, fish) and man pages, one per command, named so
  that `git help seriate` finds them; both in `ci` and in the `prototools`
  bundle. crates.io: `seriation`, `git-seriate` and `git-seriate-fdp` are
  publishable crates, released by the publish workflow like the others.
- git-seriate-fdp: a new crate and binary, `git seriate-fdp`, git-seriate
  for the protobuf descriptors embedded in executables. `extract FILE…`
  adds each executable's descriptors as a snapshot (fdp-scan's refusals
  recorded with their codes); they are stored as prototext's annotated
  text, every rendering read back before it is kept; the rule set `fdp`
  drops a `json_name` equal to protoc's default and orders fields by
  number, so that one file written by different code generators is one
  version. The descriptor schema is a repository setting,
  `seriate.fdpSchema` (spec 0453).
- git-seriate-fdp: `advise`, which reads a history of descriptors and
  writes a `fixups.yaml` for protoback settling its conflicts (copies,
  versions, moves, reused extension numbers), a `STATUS.md`, the problems
  left (version skew a descriptor pool refuses, stale importers, missing
  imports, manual files, ties, out-of-order sources), and the groups whose
  sources are candidates to fix them; `--check` tells whether the files
  are current, `--report` reads a protoback report back; a front end words
  the candidates through `advise::Wording` (spec 0454).
- git-seriate: `cli::run`, the command line as a library entry point for
  front ends with their own plugins and commands; `plugins::Composed`,
  rule sets applied in order.
- prototext-core: `helpers::json_name`, protoc's default JSON name, which
  protoback now uses too.
- git-seriate: a new crate and binary, `git seriate`, storing snapshots of
  files as git branches, each a single commit holding the files and a
  `format: 1` block saying where they come from. `add DIR`, `list`,
  `drop` and `import`; the store refuses paths git or a checkout can't
  hold, renames clashing ones `~N`, and checks every tree before writing
  it. `settle` rebuilds the recent history in the order `seriation`
  finds: the tail past a cutoff (by default the oldest new snapshot's
  build time less 60 days) re-sorted, the unchanged prefix kept as it is,
  manual commits that change no item path replayed after the snapshot
  they followed (recorded in a `Snapshot-Anchor:` trailer), the previous
  tip saved as `NAME-N`, commits signed with SSH when git is configured
  to; `--dry-run` writes nothing. `compact --cutoff DATE` garbage-collects
  the history before a date: commits that change nothing (`--level 1`, the
  default, lossless), then those whose changes are all made again later
  (`2`), then the items of snapshot commits changed again later (`3`,
  marked `reduced: true`), the tree at the cutoff always unchanged. A
  `LegacyReader` plugin reads blocks of an older format, for `settle` and
  `compact`, which writes them in `format: 1` (spec 0452).
- seriation: a new crate, the sort that orders undated snapshots of files
  by their build times, their order hints and how the files in them
  evolve, as a library with no git and no file format. A caller passes
  each snapshot's files as version keys, a way to fetch a version's bytes
  and a comparator (`LinesChars`, line and character containment, is
  provided); `sort` returns the order and a report per phase.
  `seriation-gen` writes synthetic corpora with known true orders. The
  algorithm is described in `docs/seriation/` (spec 0451).
- fdp-scan: `scan_explained`, which returns what `scan` finds and the
  candidates it refused, each with its reason (an implausible name, a
  name-only record that does not stand alone, a defect); and
  `scan_explained_with`, which scans against the caller's own
  `descriptor.proto`, for descriptors written against a fuller one than
  the stock schema (spec 0448).
- prototext-graph: `EntryScore::undeclared`, counting the undeclared
  fields a scan read, and `EntryScore::ending`, saying how a scanned
  record ended. A struct literal of `EntryScore` must now name both.
- fdp-scan: `ScanOptions`, `scan_explained_options` and
  `scan_explained_with_options`. The one option,
  `increasing_field_numbers`, requires fields in number order, as protoc's
  C++ writer emits them, and reports in `Explained::order_cuts` each record
  it ends earlier than the scan without it. Off by default: Go's writers
  don't keep that order (spec 0449).
- prototext-graph: `ScoringOpts::increasing_field_numbers`,
  `EntryScore::order_break` and `Ending::OutOfOrder`, the walk's side of
  it. A struct literal of `EntryScore` must now name `order_break`, and a
  `match` on `Ending` the new variant.
- git-seriate-fdp: `advise --report FILE --strict` exits 1 when the
  build found something the analysis didn't foresee (a finding attached
  to no problem, an idle directive), listed under `Not foreseen:`; a build
  applying `advise`'s `fixups.yaml` checks it this way rather than with
  protoback's `--fail-on W24`. `advise::Options` has a new field,
  `strict` (spec 0455).
- protoback: `--export-used`, off by default: a message or enum local to
  its file (edition 2024 and later) that another written file uses is
  written `export`, so that protoc compiles the output, each one with a
  comment and a W31 in the report; a nested one under edition 2026's
  `STRICT`, which can't be exported, is reported as W32. The descriptor
  written beside the text follows it (spec 0458).
- fdp-scan: `scan_inflating` and `scan_inflating_with`, which also look into
  zip members (stored or deflated) and gzip members, nested up to 3 deep,
  and show the caller each buffer once, through a visitor, with its origin:
  the chain of members it was found in. Limits per member (256 MiB) and
  per input (1 GiB). protoscan: `--inflate`, members skipped reported on
  stderr, and `--origin`, which prints `NAME<TAB>ORIGIN`. git-seriate-fdp:
  `extract --inflate`, each descriptor found in a member recording its
  `origin`, each member skipped a `skipped` entry. git-seriate:
  `store::Item` has `record`, entries the store keys by the path it
  stores the item under (spec 0480).
- fdp-scan: `scan_inflating_filtered`, which offers each buffer to the
  caller before scanning it: declined, it isn't scanned, but its members
  are still read and offered (spec 0482).
- fdp-scan: `scan_inflating` reads a Java class file (the input, or a zip
  member) through its string constants, decoded as protobuf-java decodes
  `descriptorData`, never its raw bytes, which cut a descriptor at its
  first byte ≥ 0x80. A descriptor that doesn't fill a run of string
  constants exactly, cut as protoc cuts `descriptorData` (400-byte parts
  before protoc 3.5, 16 000-byte since), is skipped as `cut`; a class file
  that doesn't parse, as `class-file`. Origins gain a `class` layer (spec
  0481).

### Changed

- fdp-scan: a record that declares nothing but its name, package and
  dependencies is refused unless it stands alone (`declares-nothing`):
  gzipped template records read as truncated descriptors, false versions
  of real files (spec 0483).
- protoscan: `--proto-out` writes a second descriptor of the same name
  with different bytes as `<name>~2.pb` (then `~3`…), as git-seriate's
  store names them; it used to overwrite the first. The same bytes again
  are written once (spec 0480 S7).
- nix: the Nix sources hold the files git tracks only (staged ones
  count), when the repository is a git checkout: untracked files (the
  dev-shell's `ruff.toml` and `rust-toolchain.toml`, fixtures tests write)
  no longer enter them, so a build from a checkout is the build of its
  commit. A new file reaches a Nix build once `git add`ed (spec 0479).

- nix: the main nixpkgs pin is in `nix/nixpkgs.json`, read by
  `default.nix`, as the unstable pin is in `nix/unstable.json`; nothing
  rebuilds. Downstream may read its `rev` and `sha256`: they are kept, or
  a change is said here first (spec 0478).

- prototext-pyo3, fdp-scan-pyo3, prototext-graph-pyo3: each extension's
  library is an rlib only, maturin adding the cdylib (`bindings = "pyo3"`
  declared); `cargo build` no longer writes the Python module (`cargo
  rustc --lib --crate-type cdylib` does). The Nix build sets
  `PYO3_ENVIRONMENT_SIGNATURE` as maturin does, and `workspace-hack`
  unifies libc's features on the platforms nixpkgs builds: the first
  wheel's maturin step compiles 22 crates beside its own, where it
  compiled about 130, and the build fails if it compiles any other
  (spec 0477).

- reproto, protoback: a file the descriptor pool refuses is said once on
  stderr: no W20 repeating its W19, and the files refused only through
  an import counted on their root's line, `(and N files importing it)`;
  the report, `--detailed-warnings` and `--fail-on` unchanged (spec 0474).

- git-seriate: an unencrypted key file of a type signed in-process
  (Ed25519, ECDSA) is signed from before the SSH agent is asked; the agent
  next (a public key, an encrypted file's key, an RSA file's), then an
  encrypted file's passphrase, then `ssh-keygen`. A forwarded agent's
  round trip cost a downstream 20 ms a commit (spec 0472).

- git-seriate: every history commit has an author. A commit whose author
  email is empty has none (snapshot commits, `git-seriate <>`, keep it so,
  deterministic); `settle` and `compact` author such a commit with the
  identity they commit with (`GIT_AUTHOR_*`, then `user.name` /
  `user.email`, then the committer's), its date kept, and keep any other
  author, a history commit's own through a re-sort included. Histories
  settled before are re-authored as they are rewritten (spec 0471).

- git-seriate: `settle` reads a trusted history commit's items by their
  paths, each tree decoded once per command, not by listing its whole
  tree; seriation fetches a version when a comparison first needs it, not
  every version of a file (spec 0470).

- git-seriate: `settle` takes a history commit written with today's rule
  sets and renderer as canonical, its items as they are: a re-sort no
  longer parses and renders the whole history. History commits record
  the renderer's version (`renderer:`, beside `canon_rules`); `Renderer`
  has a new method, `version`, and `history::Options` a new field,
  `verify_canon`; `compact` takes `compact::Plugins` instead of the legacy
  reader. The FDP renderer's version includes its schema's fingerprint
  (`FdpRenderer::new`, `Schema::fingerprint`) (spec 0464).
- git-seriate-fdp: renderings are no longer read back at runtime, but in
  the tests and with `seriate.checkRendering`; spec 0453 G3 amended (spec
  0465).
- git-seriate: `compact` with nothing before its cutoff still converts
  and marks the commits after it.

- One protobuf release, v36.2, behind every copy of `descriptor.proto`
  and the other well-known types: the vendored upb, the built-in
  descriptors reproto and protoback fill in, prototext's prebuilt
  fixtures and WKT graph, fdp-scan's corpus, the protoc the builds run
  and Python protobuf (7.36.2), all named once in `nix/protobuf.nix`.
  `ci` fails when a copy is from another release (`upb-release-check`,
  `descriptor-copies-check`). Both tools' built-in `descriptor.proto` was
  protobuf 34.1's: a rendered `google/protobuf/descriptor.proto` now has
  35.x and 36.x's additions, a text input may hold `EDITION_2026`, and an
  input without its own `descriptor.proto` gets edition 2026's defaults
  (spec 0460).

- git-seriate-fdp: `advise --report` reads W24, each attached to the
  `stale-importer` problem of its importer and move; and a file refused
  because its import was, with what is said of it, is attached under the
  root refusal instead of standing alone as a `build` problem (spec
  0455).
- fdp-scan, protoscan: a descriptor ends before an `edition` no writer
  sets (one without `syntax: "editions"`, or outside `EDITION_2023` to
  `EDITION_UNSTABLE`); one left with its name only is refused, with the
  new reason `ImplausibleEdition` (`implausible-edition` in `git
  seriate-fdp extract`'s records). A `match` on `Reason` must name it.
  Bytes after a descriptor that read as such a field (a `p` and a small
  byte) are no longer taken for its own (spec 0456).

- fdp-scan, protoscan: a field the stock `descriptor.proto` does not
  declare, nested in one it does (an option it lacks), no longer cuts the
  descriptor before the field holding it; it is read and kept. Binaries
  built against a fuller `descriptor.proto` lost a third of their
  descriptors' contents this way. An undeclared top-level field still
  ends the descriptor (spec 0448).
- fdp-scan, protoscan: a descriptor ends before a `public_dependency` or
  `weak_dependency` index with no matching `dependency`, which protoc
  never writes; one left with its name only is refused, with the new
  reason `DanglingDependency`. Bytes after a descriptor that happen to
  read as such a field (Go's string data, random neighbors) are no longer
  taken for its own, and a Python module's options string in a `.pyc` is
  no longer reported as a descriptor (spec 0449).
- fdp-scan, protoscan: a `.proto` name is plausible only if each path
  component is made of `A-Z a-z 0-9 _ . + -`, which drops the Java
  codegen templates every `libprotoc` used to yield as five descriptors.
  A descriptor holding only its name, protoc's output for an empty file,
  is found when it stands alone.

- reproto and protoback say where they wrote the `.proto` files, and how
  many: `  protos:     DIR (N files)`, after the schema database's summary,
  or at the end of "Rendering proto files" without one. Nothing is printed
  in a dry run or under `--quiet`. With `--schema-db-out`, `-O` defaults
  to the database's stem followed by `/proto`, which nothing said.
- reproto reads descriptors in the text format with prototext's own
  parser, each file once, in import order, with the files it imports
  (specs 0426, 0427), instead of Python's `text_format`. Custom options
  printed by number, which `text_format` dropped, are kept; options
  printed by name resolve from the input; where the text leaves a value's
  framing open, the likely one is taken, with a warning naming the field.

### Removed

- reproto: the variant key `annotation_modules` (spec 0018) and the
  Python modules it imported. Declarations come from the input: a file
  declaring options is given as any dependency, on the command line or
  under `-I`. A variant that still has the key is read as before, the key
  ignored.

### Fixed

- protoback: under `--repair-skew`, a file the repairs make whole was
  still refused by the descriptor pool (W19), its importers with it, and
  left out of the schema database (W20): the pool now loads the repaired
  descriptors; the `.pb` written beside the text is the repaired one
  (spec 0473).
- protoback: under `--repair-skew`, a file extending a message that no
  file of the run defines (its file a missing dependency) was refused by
  the pool though its text comments the extension out; the pool now loads
  it without, and the `.pb` leaves such an extension out inside a message
  too (spec 0476).

- reproto, protoback: a file the descriptor pool refused (W19) was
  written without any file option, its editions features among them
  (`enum_type = CLOSED` dropped made its enums open), with only an
  `OMITTED[render]` comment; its options are now rendered, a custom one
  whose extension isn't available an orphan with W22 (spec 0475).

- reproto: an edition it can't name (unset, or not in the imported
  Python protobuf's enum) was written `edition = "UNKNOWN";`; it is a W6,
  the file not written, as in protoback (spec 0467).
- git-seriate-fdp: `advise --report` left a W4 on a file its pool refused
  for a refused import as `build` (and so failed `--strict`); it attaches
  under that import's root (spec 0468).

- reproto, protoback: an `extend` block whose every field is commented
  out (its extendee or type in no file) was written with its `extend`
  line and brace as code, an empty block protoc refuses before naming the
  missing import; the block is now commented out whole (spec 0459).

- protoback: an editions file of an edition its own table didn't name,
  edition 2026 among them, was left unwritten with no warning, nothing in
  the report and exit status 0. The edition is now named from the input's
  `descriptor.proto`, then the vendored one; an edition none names is a
  W6 with its reason, and a file not written always has a warning (spec
  0457).

- git-seriate: `list`, `drop` and `import` now read snapshot branches in
  an older format through the front end's legacy reader, as `settle` and
  `compact` do; they used to see none of them, so `drop` couldn't delete
  what `settle` had merged, and `import` copied nothing (reported by the
  downstream implementation).
- reproto, protoback: `--emit-extension-ranges` no longer refuses a
  schema holding a message set (`option message_set_wire_format`), whose
  `extensions 4 to max` protoc writes up to 2^31 − 1: the scoring graph
  clamps extension ranges to the largest field number, 2^29 − 1, which is
  all a tag can carry. The descriptor set keeps the range as protoc wrote
  it (spec 0238 S3).
- reproto reads a directory input, or a directory under `-I`, in sorted
  path order, not in the order the filesystem lists it: which of two
  files holding the same descriptor is kept (W7), and the order files are
  processed in, no longer depend on how the directory was written
  (spec 0428).
- reproto adds the files of one rank to its descriptor pool in the order
  it found them, not in an order set by memory addresses: the schema
  database's file order, which of two files defining one symbol is kept
  (W3), and the order of the warnings no longer depend on the machine or
  the Python running it (spec 0428).
- reproto: an import it leaves out, its file missing or pruned, no
  longer shifts the `public` and `weak` imports after it onto other
  files; the file's options, which upb then refused, render again
  (spec 0424 S1).
- reproto: a custom option whose value is a message prints its map
  fields, entries in the order they were written, instead of crashing;
  its extensions as `[pkg.ext]`, and its groups by their type's name
  with their fields, which protoc could not read back (spec 0424 S1).
- reproto: custom options on a oneof or an extension range are no longer
  left out (spec 0424 S1).

## 0.3.6 — 2026-10-24

### Fixed

- reproto's completion scripts are printed as they are, whatever Click
  8.x prints after them; with Click 8.4, a test of 0.3.5 failed on the
  missing last newline, which made 0.3.5 fail to build in nixpkgs
  (spec 0423).

## 0.3.5 — 2026-10-24

### Added

- **reproto completes in zsh and fish**, as in bash (spec 0422): the
  descriptor files relative to `-I` and an `-I` blob's members included.
  reproto prints each shell's script, `_REPROTO_COMPLETE=bash_source`
  (or `zsh_source`, `fish_source`), so a pip install has them too; the
  Nix packages install all three.

### Changed

- **prototext and protolens read schemas through upb**, Google's C
  protobuf runtime, instead of prost-reflect (specs 0415, 0417):
  editions schemas load, where prost-reflect panicked on them. A schema
  file that cannot be loaded is skipped and reported, instead of ending
  the run. protoscan reads descriptor names without prost (spec 0418);
  no tool depends on prost any more. Outputs are byte-identical on our
  golden corpora; protolens starts 4 times faster on googleapis, in a
  quarter of the memory.
- **A schema database keeps editions files as editions** (spec 0421),
  and so do the `.proto` files written beside it. `--schema-db-out`
  converted them to proto2, which cannot express every editions
  feature: a delimited message field that is not a group decoded as a
  type mismatch. prototext and protolens 0.3.4 and older, on
  prost-reflect, panic loading such a database: to build one for them,
  pass `--force-proto2-for-editions`, as for any reader without
  editions support, such as prost-reflect.

### Fixed

- A group's header is named by its type only when protoc does so
  (spec 0415): an editions delimited field that is not group-like goes
  by its own name, as in protoc's text format.

## 0.3.4 — 2026-10-15

protolens only: every other tool is unchanged, republished under the
shared version.

### Changed

- **protolens's editor key opens your editor** (spec 0420): `VISUAL`,
  then `EDITOR`, then `nvim` if installed, else `vi`, run as git runs
  it, with your own configuration. Neovim is reused across presses and
  positioned at the line and column, as before; Vim at the line and
  column; any other editor at the line. A Ctrl-C in the editor no longer
  ends protolens.

### Removed

- protolens's bundled Neovim configuration and `PROTOLENS_NVIM_CONFIG`:
  protolens no longer replaces your Neovim configuration with its own.
  Language support for `.proto` files is your editor setup's, as for any
  other file. The Nix package bundles no Neovim or buf.

## 0.3.3 — 2026-10-12

### Added

- **protolens on crates.io** (spec 0414), as `prototext-lens`, since the
  `protolens` crate belongs to an unrelated project:
  `cargo install prototext-lens` installs the `protolens` program. The
  textproto grammar it uses is published too, as the `tree-sitter-textproto`
  crate, as it is on PyPI.

### Fixed

- `reproto-instantiate-schema --version` crashed with `RuntimeError:
  'reproto' is not installed`; it prints its version, like `reproto`
  (spec 0413). The build now checks `--version` on every installed
  program, not only the main one.

### Removed

- The `prototext-gen-man`, `reproto-gen-man` and
  `reproto-instantiate-schema-gen-man` programs, which existed only to
  write man pages, and took `--version` for a directory to write them
  in. The man pages come from `PROTOTEXT_GEN_MAN=<dir> prototext` and
  `REPROTO_GEN_MAN=<dir> reproto` instead, as protoscan's and protolens's
  do (spec 0413).

## 0.3.2 — 2026-10-11

### Changed

- **Releases are published from CI** (spec 0412): a release tag builds
  the crates and wheels, and, once the maintainer approves, uploads them
  to crates.io and PyPI with trusted publishing.
- This is the first release on crates.io and PyPI since 0.2.1: 0.3.0 and
  0.3.1 were tagged but never uploaded, so their changes, below, reach
  the registries with this one.

## 0.3.1 — 2026-10-11

### Changed

- **protoscan is a Rust binary** (spec 0407), with the same command line
  and output, built on a new scanner crate, `fdp-scan`, which the
  `fdp_scan_lib` Python extension now wraps. It gains bash completion that
  handles `:`, `=` and quotes (spec 0406), zsh and fish completions, a man
  page and `--version`. Install it with `cargo install protoscan`; the
  Python package `protoscan` is no longer published.
- **The PyPI wheels are built by maturin and setuptools** from each
  package's `pyproject.toml` (specs 0409, 0411), instead of being
  assembled by hand: they now carry their type stubs and complete
  metadata. The macOS wheels are tagged `macosx_14_0`, the macOS version
  they are built for; they had claimed `macosx_11_0`.
- **`prototext-reproto` declares its dependencies** (spec 0411): the
  three extensions, `tree-sitter`, and the textproto grammar, now
  published as `tree-sitter-textproto` (module `tree_sitter_textproto`).
  `pip install prototext-reproto` gives a working reproto; until now the
  wheel installed and failed at import. `lark`, which it never used, is
  no longer required.

- **protolens's editor key works with whatever is installed** (spec
  0410). Without Neovim, it says `nvim not found on PATH: install Neovim
  to use the editor key`. Without buf, Neovim still opens the file,
  highlighted, and shows one notice that go-to-definition is unavailable,
  instead of failing to start buf's language server on every `.proto`.

### Deprecated

- **protoscan `--proto_out`**: use `--proto-out`, spelled like every other
  long option. The old spelling still works, prints a warning, and will be
  removed in a later release.

### Fixed

- The Python extensions' type stubs name their real module: the
  `prototext-codec` stub declared `register_schema` as returning an
  undefined `prototextSchemaHandle`, and the `prototext-graph` stub lacked
  `build_fds_index`'s `ext_to_file` parameter.

## 0.3.0 — 2026-10-10

The first release with one version for every tool, crate and Python
package, from github.com/douzebis/prototools.

### New

- **protolens**, an interactive terminal browser for binary protobufs:
  type inference with per-range heat cues, the raw bytes behind every line,
  overrides, search, export, and guided scripts.
- **prototext**: `is-canonical`; whole-file scoring; a truncated message
  says which fields it is missing, and a truncated field keeps its declared
  type.
- **reproto**: reads a blob as a root, and applies the FDP plugin at every
  parse.
- **protoscan**: asks the schema where a descriptor ends.

### Changed

- Bash completion for prototext and protolens no longer depends on bash's
  word splitting: arguments containing `:` or `=`, quoted paths and escaped
  spaces complete correctly, and a completion never corrupts the line.
- Scoring: a bool is any varint, and a packing mismatch scores net zero.
- The builds need no `protoc` or `reproto`: the descriptors and the WKT
  scoring graph they used to generate are committed.

## 0.2.1 — 2026-06-19

prototext, protoscan and reproto, as published on crates.io and PyPI.
