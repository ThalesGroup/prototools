<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0554 — prototools-mcp: a catalog of databases, a session default, and loud choices

Status: implemented
Implemented in: 2026-12-09
App: prototools-mcp, prototools-complete
Refs: docs/specs/0543-mcp-server-for-agents.md (S2, the database; S3,
        the roots; G2, every result names its database),
        docs/specs/0547-mcp-after-run-4-paths-filters-batches.md (S1, S2,
        paths relative to the first root, errors naming it),
        docs/specs/0553-one-convention-for-the-command-lines-and-the-server.md
        (C2 `-d, --db`, C7 old spellings, C8 the server's parameters)

## Background

The server's database is fixed when it starts: `--db`, else
`PROTOTOOLS_DB`, else the built-in well-known types (0543 S2). A call
may name another one by path. A downstream user runs agents with one MCP
entry per client and reports three problems:

- **The path lives in the client's entry.** An entry naming a machine
  path can't be committed, and changing databases means editing the
  entry and restarting the server.
- **A wrong database shows late, or not at all.** A wrong `db` in a call
  shows only when the call fails. Its error gives the path as written,
  not the root it was resolved against, so a server and an agent that
  see different file systems (a sandbox's mount points) can't tell why.
  With no `--db`, the server silently answers from the built-in types.
  An agent that forgot the database gets "no type fits" verdicts, not an
  error.
- **The model can't ask what the server sees:** its roots, which
  databases exist, which one answers by default.

A relative `--root` already resolves against the server's working
directory (`canonicalize`), which is what lets a committed entry say
`--root work` where the client starts the server in the workspace. Nothing
says or tests it.

## Goals

- **G1.** A catalog: databases known by name, each with a path and a
  one-line description, checked at start-up.
- **G2.** A session default that the model can set (`use_db`), seeded
  by the operator's `--db`. Without one, a call that needs a database
  fails with an error that lists the catalog.
- **G3.** Choosing a database fails loudly, at once. The error names the
  path as given, the absolute path, and the root it was resolved
  against. Whether the scoring graph is present is said when the
  database is chosen, not at the first guess.
- **G4.** An `about` tool: the roots and where they came from, the
  catalog and each entry's status, the session default and where it came
  from, the server's version.
- **G5.** The command lines take a catalog name wherever they take
  `-d, --db`, with the same checks and errors.

## Non-goals

- **N1. The agents' kit:** a guide, an entry template per client, and an
  installer. Each is a later spec, if any. The guide waits for step 4,
  the manual.
- **N2. Editing the catalog from the server.** The catalog is the
  operator's. The model chooses among its entries, or names a path under
  the roots, as today.
- **N3. Restoring a session default after a restart.** Clients restart
  servers after a timeout. A server starts with the operator's default,
  or none, and says so (S7). Keeping the model's choice across restarts
  would need state outside the process, for a case `about` already shows.
- **N4. Loading every catalog entry at start-up.** S2 checks each entry
  without loading it. A large database takes seconds and memory to load,
  and most sessions use one entry.
- **N5. The client's roots** (MCP's `roots/list`). The roots are the
  operator's fence, not the model's or the client's view: see
  Alternatives.

## Specification

- **S1. The catalog file.**
  - Read at start-up from `--catalog FILE`, else from
    `PROTOTOOLS_CATALOG`. The command lines read only the variable (S9).
  - The format is TOML, written by hand. Each `[db.NAME]` table has a
    `path` (a descriptor set, or a directory as `protoback --db-out`
    writes it) and an optional `description` of one line:

    ```toml
    [db.wkt]
    path = "dbs/wkt"
    description = "the well-known types, for tests"
    ```

  - `NAME` matches `[A-Za-z0-9_.-]+` and holds no `/`, so that it can't
    be taken for a path.
  - A relative `path` is relative to the catalog file's directory, not
    to the working directory, so that a catalog committed with its
    databases works from anywhere.
  - A catalog that doesn't parse, or has a bad name, an unknown key or
    a description of more than one line, stops the server at start,
    exit 1. The error names the file, and the line for a syntax error or
    an unknown key, the entry for a bad name. A wrong catalog is the
    operator's, and it is wrong for every call.
  - The catalog's entries are the operator's choice, like `--db`, so
    they need not lie under the roots. A path given in a call still must
    (0543 S2).

- **S2. Each entry checked at start-up, without being loaded.**
  - **Available:** the path exists and is readable, and is either a
    file or a directory holding `db.desc`. The record notes whether the
    scoring graph (`hopcroft.rkyv`) and the index (`index.rkyv`) are
    present.
  - **Missing:** anything else, with the reason: the path as written,
    the absolute path, and the OS error.
  - A missing entry doesn't stop the server. It is listed as missing in
    `about` and in S4's error. Choosing it fails with that reason.
  - The file and type counts come from the database's index, read when
    it is first loaded, as today.
  - One line per entry on stderr at start: name, status, graph or none.

- **S3. The value of `db`.** A call's `db` (and `use_db`'s, and `--db`'s
  on the command line, S9) is read as:
  - **a catalog name** when it is one;
  - **else a path,** as today. In a call it is resolved against the
    first root and must lie under the roots. In `--db` it is resolved
    against the working directory.

  A value that is both a catalog name and an existing path relative to
  where it would resolve is refused, naming both. A name holds no `/`
  (S1), so `./NAME` always means the path.

- **S4. The order of choice,** for a call that reads a database:
  1. the call's `db`;
  2. else the session default, set by `use_db` (S6);
  3. else the operator's default: `--db`, else `PROTOTOOLS_DB`, else
     `PROTOTEXT_DESCRIPTOR_SET` (0553 C7). It seeds the session default
     at start-up;
  4. else, **when a catalog is given, an error** that lists the
     catalog's entries, each with its status and description. It says
     to pass `db` or call `use_db`;
  5. else, with no catalog and no default, the built-in well-known
     types, as today, so that a server started bare keeps working.
     `about` and every result name it as `built-in`, and the server's
     stderr line says so at start.

  There is no other fallback. A chosen database that fails to load is
  an error, never a fallback to the next step.

- **S5. Choosing fails loudly** (G3). The first call with a given `db`,
  `use_db`, the operator's `--db`, and a catalog entry chosen:
  - check it (S2's check) and load it now. An error names the value as
    given, the absolute path, and the root (or, for `--db` and the
    catalog, the directory) it was resolved against. Every relative path
    a call names now gets the same error, not only `db`
    (`data/x.bin (/root/data/x.bin, relative to the root /root)`);
  - a database without its scoring graph is accepted, and the answer
    says so (`"graph": false`). decode and show_type work without it;
    guess_type and findings fail on it, naming the graph's path, as
    today (0540 S3);
  - the operator's `--db` failing to load stops the server at start,
    exit 1, as today.

- **S6. `use_db(db)`,** a new tool.
  - Sets the session default to `db` (S3), after S5's checks. The answer
    is the database as every result names it (`{path, files, types}`),
    plus its catalog name if any, `graph`, and what it replaced.
  - A failing `use_db` leaves the session default as it was.
  - The server speaks to one client over stdio, so a session is the
    process: the default lasts until the server stops.

- **S7. `about()`,** a new tool. It loads nothing:
  - `version`: the server's version;
  - `roots`: each root, and `source`: `--root` or `working directory`;
  - `catalog`: the file (or `null`), and each entry with name, path,
    description, status (S2), graph and index;
  - `default`: the session default's name or path, and `source`:
    `use_db`, `--db`, `PROTOTOOLS_DB`, `PROTOTEXT_DESCRIPTOR_SET`,
    `built-in`, or `none` (S4 step 4 applies);
  - `loaded`: the databases kept loaded, most recently used first.

- **S8. The roots** are `--root`, else the working directory, as today.
  - A relative `--root` resolves against the server's working directory.
    The help says so.
  - A path is under a root when its canonical form (every symlink
    followed, `.` and `..` resolved) lies, component by component, under
    a root's canonical form, as today (0543 S3). A relative path is
    joined to the first root first; an absolute one may lie under any
    root.
  - The operator's paths, `--db` and the catalog's entries, are not
    checked against the roots.

- **S9. The command lines** (G5). `prototools_complete::db::resolve`,
  which every tool's `-d, --db` goes through (0553), applies S3 against
  `PROTOTOOLS_CATALOG`, with S1's checks. So do `for_completion` and the
  completion of `--db`'s value, which offers the catalog's names beside
  files where `--db` has a completer (prototext, protolens). A catalog
  that doesn't load is a failure, exit 1, but only when the value can be
  a name: a run naming a path never reads the catalog. No tool gains a `--catalog` flag: the variable is set once, in
  the shell or the workspace's environment.

- **S10. Every result keeps naming its database** (0543 G2), and adds
  `catalog_name` when it came from the catalog.

- **S11. Instructions and descriptions.** The server's instructions say
  the order of choice in one sentence, and that `about` shows it. The
  descriptions of `use_db` and `about` keep to three sentences (0543
  S11). The inventory (0552) gains both tools and `--catalog`.

## Alternatives considered

- **No database without a catalog, ever** (an error at step 5 too).
  This would break every bare server and every test that starts one with
  no `--db`. The built-in types are a real database, named in every
  result. The silent case worth closing is the catalog's: an operator
  who wrote one meant a choice to be made.
- **The client's roots** (MCP's `roots/list`), where no `--root` is
  given. The roots are the fence the operator sets on what a call may
  read; the databases a model builds are reached by path under them, and
  need no say from the client. The feature is also deprecated by MCP's
  SEP-2577: rmcp marks `list_roots` deprecated, and the protocol from
  2026-07-28 forbids requests from server to client. The client's roots
  added to, or replacing, `--root` would also widen what the operator
  allowed.
- **A catalog in JSON, or tab-separated like protoscan's index.** It is
  written by hand: TOML has comments and needs no escapes. Its parser is
  already in the lock, through prototext, so the lock doesn't change.
- **Catalog paths relative to the working directory.** A committed
  catalog would then work only from one directory, the problem the
  downstream user reports for entries.
- **Loading each entry at start-up** to check it. See N4.

## Test plan

In prototools-mcp/tests/server.rs unless said otherwise:

prototools-complete's `catalog` unit tests check the file itself (paths
relative to it, bad files, name or path); `db_resolves_in_c7_order` adds
catalog names and their source.

1. `catalog_entries_are_checked_at_start`: one available entry, one
   missing; `about` lists both, the missing one with its reason; the
   server runs.
2. `a_bad_catalog_stops_the_server`: a parse error, a name with `/`, an
   unknown key; each exits 1 naming the file and what is wrong.
3. `catalog_name_or_path`: `db` as a name, as a path, as `./NAME`, and a
   value that is both, refused.
4. `order_of_choice`: S4's five steps, each made the one that answers,
   with `about`'s `default.source` matching.
5. `no_default_with_a_catalog_lists_it`: a call without `db` fails, and
   the error lists the entries.
6. `use_db_sets_and_a_failure_keeps`: `use_db` changes the default; a
   failing `use_db` leaves it unchanged.
7. `choosing_fails_loudly`: a missing path in `use_db` and in a call's
   `db`; the error has the value given, the absolute path, the root.
8. `a_database_without_its_graph`: `use_db` answers `graph: false`;
   decode works; guess_type fails naming the graph's path.
9. `relative_root_is_the_working_directory`: `--root work` started in a
    temporary directory.
10. prototext e2e `db_takes_a_catalog_name`: `-d NAME` through
    `PROTOTOOLS_CATALOG`; both name and path, exit 2; a missing entry
    exits 1 with its reason.
11. The inventory and help-lint tests, updated.

## Measured outcome

- Every test above passes, and `scripts/check` passes.
- **The lock** gains two edges, prototools-complete to `serde` and to
  `toml` 0.8, both already in it. There is no new package, and hakari's
  workspace-hack is unchanged (`cargo hakari generate --diff` is empty).
- **Also fixed:** prototext's `--type` completion read a `--db-out`
  directory as a file and offered nothing. It reads the directory's
  `db.desc`, as a run does.
- **Not done:** `protoback instantiate` and the server have no completer
  for `--db`'s value, so they offer no catalog names.
