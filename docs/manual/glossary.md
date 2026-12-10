<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# Glossary and pairing: the words of the command lines and the server

Status: draft, step 1 of the manual pass (spec 0552). Written by hand
from the generated inventories in `inventory/`, which list every
command, option and server parameter as the parsers give them. This file
proposes nothing. It records, for each idea, every spelling in use
today, so that the conventions (spec 0553) can choose one.

Sources:
- the inventories, generated 2026-12-09 on main;
- a downstream study of the six command lines (2026-12-05), checked
  against release B.1 on 2026-12-09;
- the run reports' feedback on the server.

## 1. One idea, its spellings today

Each idea gets the name the manual would use, then every spelling found
in the inventories.

### The database

A `FileDescriptorSet` (`.desc`), with its sidecars (`<stem>/hopcroft.rkyv`,
`<stem>/index.rkyv`, `<stem>/proto/`), that decoding and scoring read.

| where | spelling | value |
|---|---|---|
| prototext (global) | `--descriptor-set`, hidden `--descriptor` | `DESCRIPTOR_SET_FILE` |
| protolens (global) | `--descriptor-set` | `DESCRIPTOR_SET` |
| `protoback instantiate` | `--descriptor-set`, hidden `--descriptor` | `DESCRIPTOR_SET` |
| prototools-mcp, server | `--descriptor-set` | `PATH` |
| prototools-mcp, tools | `descriptor_set` | string |
| environment | `PROTOTEXT_DESCRIPTOR_SET` | declared to the parser in prototext, protolens and the server; read by hand in `protoback instantiate` |
| protoback, written | `--schema-db-out` (hidden `--build-schema-db`) | `FILE`: `X.desc` beside a directory `X/` |

**Clash:** `protoback --descriptor NAME` is not a database. It names the
`descriptor.proto` the input was compiled against.

### A root

A directory, or a binary, against which relative paths are resolved.

| where | spelling | meaning |
|---|---|---|
| prototext (global) | `-I, --input-root DIR` | one directory, the base of relative inputs |
| protolens (global) | `-I, --proto-root` (env `PROTOTEXT_PROTO_ROOT`) | where `.proto` sources are found |
| protoback | `-I, --desc-root PATH`, repeatable, hidden `--pb-path` | descriptor search roots, directory or binary, as `protoc -I` |
| prototools-mcp | `--root DIR`, repeatable | what tool calls may read; the first root resolves relative paths |
| git-seriate | `roots` (a command) | the tips of a history's lineages, laid out as `-I` roots |

**Clash:** `-I` has three meanings across three tools. "Root" also means
the root message type in prose (section on the type).

### An output directory

| where | spelling |
|---|---|
| prototext (global) | `-O, --output-root DIR` |
| `protoback instantiate` | `-O, --output-root OUTPUT_ROOT` |
| protoback | `-O, --proto-out DIRECTORY`, hidden `--output-root`; `--no-proto-out` |
| protoscan | `--proto-out DIR`, hidden `--proto_out` |
| `git seriate roots` | `--out DIR` (required) |
| `git seriate-fdp advise` | `--out DIR` |

**Clash:** four spellings. `--proto-out` writes `.pb` binary in
protoscan and `.proto` text in protoback.

### An output file

| where | spelling |
|---|---|
| prototext (global), protolens `export`, `script`, `findings` | `-o, --output` |
| protoback | `--report-out FILE`, `--scoring-html-out FILE`, `--schema-db-out FILE` |
| git-seriate `add`, git-seriate-fdp `extract` | `--tar-out FILE` |
| `git seriate settle` | `--order-out FILE`, `--highs-arrows-out FILE`, `--highs-verdicts-out FILE` |
| `git seriate-fdp advise` | `--report FILE` |

The `-out` suffix names a file written beside the main result. Only
`advise --report` departs from it.

### A list read from a file

| where | spelling |
|---|---|
| `git seriate score`, `accept`, `lineage set` | `--from FILE` |
| `git seriate add` | `--builds FILE` |
| `git seriate-fdp extract` | `--files-from FILE` |

### The input and its range

A file, or a byte range of one, written `FILE@START..END`, or a chain of
origins (`FILE@zip@16!NAME!zstd@8!0..55`), as protoscan prints it.

| where | spelling |
|---|---|
| prototext `decode`, `encode`, `list-schemas`, `score`, `is-canonical` | positional `PATH`, several |
| protolens | positional `BLOB` (before the subcommand) |
| protoscan | positional `FILE`, one only |
| protoback | positional `DESCRIPTOR_FILES`, several, relative to `-I` |
| git-seriate-fdp `extract`, `hints` | positional `FILES`, several |
| git-seriate `add` | positional `DIR` |
| prototools-mcp | `blob` (`path`, `base64` or `hex`); `address_range`: `path` |

### The type

The message type a blob is decoded as, fully qualified, leading dot
optional.

| where | spelling |
|---|---|
| prototext `decode`, `score` (required), `is-canonical` | `-t, --type NAME` |
| protolens (global) | `-t, --type TYPE` |
| `protoback instantiate` | positional `FQDNS`, several, with no help text |
| prototools-mcp `decode`, `findings` | `type` |
| prototools-mcp `show_type` | `name` |

**Candidates**, which narrow the types ranked, are spelled the same
everywhere: `--candidates GLOB` and `--candidate-files GLOB`
(`candidates`, `candidate_files` in the server).

### A field path

`3[2]/1`: field numbers, with an occurrence index.

| where | spelling |
|---|---|
| `prototext decode`, `protolens export` | `--field FIELD` |
| `protolens findings` | `--field PATH` |
| prototools-mcp `decode`, `findings` | `field` |
| `protolens export` | positional `PATH`: wire positions, not field numbers |

### Seeds

| where | spelling | meaning |
|---|---|---|
| protoback | `-s, --seed TEXT`, repeatable | a graph root kept, by name or path; `-p, --prune` the opposite |
| `protoback instantiate` | `--seed SEED` | a random seed |

### Workers, verbosity, directory

| idea | spellings |
|---|---|
| workers | protolens `-j, --jobs JOBS`; prototools-mcp `-j, --jobs N`; protoback `--jobs N` (no `-j`) |
| quiet | prototext (global), protoback, `protoback instantiate`: `-q, --quiet`; protoscan, protolens, git-seriate: none |
| verbose | git-seriate, git-seriate-fdp: `--verbose` (global, no `-v`); others: none |
| change directory | git-seriate, git-seriate-fdp: `-C DIR` (no long form) |
| filter file | protoback: `-C, --filter-config FILE` |

**Clash:** `-C` changes directory in git-seriate, and names protoback's
filter file. `git seriate-fdp advise --out` writes a filter file that
protoback then reads with `-C`.

### Snapshots, histories, lineages

| idea | spellings |
|---|---|
| snapshots named on the command line | positional `IDENTITIES` (`score`, `forget`, `accept`, `lineage set`, `lineage unset`); `BRANCHES` (`settle`); `--glob GLOB` (`prune`) |
| the history written | `--into INTO` (`settle`, `score`, `compact`, `forget`, `roots`, `advise`); `--into NEW` (`migrate`) |
| a lineage | `--lineage LINEAGE` (`score`, one); `--lineage NAME` (`roots`, `advise`, repeatable); `--keeps-as LINEAGE` (`retention`); positional `NAME` (`lineage set`, `lineage list`) |
| every one | `prune --all` (every snapshot of the store); `retention --all` (with `--keeps-as`: every `keeps` snapshot, stated or not) |
| a dry run | `--dry-run` on `settle`, `compact`, `forget`, `prune`, `accept`, `lineage set`, `lineage unset`, `migrate`, and protoback |

### Limits and pacing

| idea | spellings |
|---|---|
| how many results | `list-schemas --top N`; server `guess_type` `top` |
| nodes swept | `protolens findings --max-nodes N`; server `max_nodes` |
| fields per result | server `decode` `max_fields` (no command-line twin) |
| depth | server `decode` `max_depth` (levels decoded); `protoback instantiate --max-depth` (levels generated); server `show_type` `depth` |
| continuing | server `cursor` (no command-line twin) |
| inflating | protoscan `--max-member MIB`, `--max-total MIB` |
| the server's budgets | `--max-blob BYTES`, `--max-result BYTES`, `--deadline SECONDS` |

## 2. Pairing: the server beside the command line

| server tool | command-line form | missing |
|---|---|---|
| `guess_type` | `prototext list-schemas` | the server has no `--min-score`, `--assume-binary`, `--detailed-score` |
| `decode` | `prototext decode` (text); `protolens export` (text, binary, payload, range) | `max_fields` and `cursor` exist in the server only; the command line's output is text, the server's is a list of fields |
| `findings` | `protolens findings` | the same parameters; the server's `cursor` exists in the server only |
| `show_type` | none | a command-line form |
| `address_range` | none | a command-line form |
| `scan` | `protoscan` (`--origin`) | `--out-dir`, which writes files; the server's `place` is the command line's origin with the path in front |
| `score_type` | `prototext score` | `--assume-binary`: the server's blob is binary |
| `is_canonical` | `prototext is-canonical` | the server reads one blob per call |
| `hints` | `git seriate-fdp hints` | none |
| `store_list`, `store_lineage_list`, `store_score`, `store_retention`, `store_advise` | `git seriate-fdp list`, `lineage list`, `score`, `retention --states`, `advise --json` (`--check`) | `score --from`; `retention --keeps-as`, `--all`; `advise --out-dir`, `--strict` |
| `store_roots` | `git seriate-fdp roots` | the directories: the server gives the order only (0555 N4) |
| `store_settle`, `store_forget`, `store_prune`, `store_accept`, `store_compact`, `store_lineage_set`, `store_lineage_unset`, `store_migrate` | the same commands with `--dry-run` | every call is a dry run; files written beside (`*-out`), `--from` files, settle's research options |
| none | `protoback`, `protoback instantiate` | out of the server: both write files (0543 N4) |
| none | `prototext encode`, `decode`'s text | out of the server (0543 N4); `decode` gives fields |
| none | `git seriate add`, `import`, `-fdp extract`, `drop` | out of the server: they write; `drop` is `prune`'s former name |
| none | the generic `git seriate` front end | the server opens stores with git-seriate-fdp's kit (0555 D1) |

## 3. Observations for step 2, not yet classed

These are facts from the inventories. Step 2 classes each finding as
help only or a behavior change, and proposes a convention.

1. **Placeholders:** about 95 values show a placeholder derived from the
   field's name (`INTO`, `CUTOFF`, `SETTLING_DAYS`,
   `OVERRIDE_PREVIEW_BYTE_BUDGET`). Others were chosen (`N`, `FILE`,
   `DIR`). Most are in git-seriate, git-seriate-fdp, protolens and
   `protoback instantiate`.
2. **Arguments with no help:** `settle --settling-days` (both seriation
   tools) and `protoback instantiate`'s `FQDNS`.
3. **Environment variables declared to the parser:**
   - three are declared: `PROTOTEXT_DESCRIPTOR_SET`,
     `PROTOTEXT_PROTO_ROOT`, `PROTOTEXT_MIN_SCORE`;
   - the rest are read by hand and written in prose only, where the
     inventory can't see them: `PROTOBACK_PROFILE_PATH`, the completion
     and man-page hooks, and the database in `protoback instantiate`.
4. **`-h` the same length as `--help`:** git-seriate and git-seriate-fdp
   at the top. `protoback -h` gives 104 lines, against 196 for
   `--help`. `settle -h` gives 52 lines in both seriation tools.
5. **Spec numbers in help:**
   - protolens cites 17 to 21 on every screen, mostly in its global
     options;
   - protoback cites 10;
   - git-seriate's and git-seriate-fdp's `settle` cite 6 each;
   - the rest cite 0 to 4.
6. **Server defaults:** the server's parameters state their defaults in
   prose ("default 4"), never in the schema's `default`.
7. **protolens' `quit`** runs every startup phase and exits: a
   benchmark target, listed to users beside `export`, `script` and
   `findings`.
8. **Help that is out of date:**
   - `protoscan --inflate` says "zip and gzip", but it reads zstd too
     (0548);
   - `protoback --move` mentions `variants:`;
   - `--builtin`'s prose lists 8 of its 12 values.
