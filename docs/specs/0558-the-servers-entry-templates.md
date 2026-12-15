<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0558 — The server's entry templates, and the operator's page in the package

Status: implemented
Implemented in: 2026-12-15
App: prototools-mcp, docs/manual
Refs: docs/specs/0554-mcp-database-catalog-and-roots.md (the catalog, a
        relative `--root`; N1 left the kit to a later spec),
        docs/specs/0556-the-manual.md (`agents.md`; N5 left client setup
        out),
        docs/specs/0562-the-server-serves-the-agents-guide.md (the
        agents' part of the same request)

## Background

A downstream user runs agents on the server through several MCP
clients. Each client reads its servers from a file of its own, and the
entries are written by hand:

- **They carry machine paths.** The command is a store path and the root
  an absolute one, so an entry can't be committed, and each upgrade
  edits every client's file.
- **Clients don't read the same format.** Most read a JSON object of
  servers, each with `command`, `args` and `env`; some accept comments
  and trailing commas in that file, others don't; one reads TOML.
- **Nothing installed says how.** How to set the server up is nowhere in
  what the package installs.

They asked for an entry template with no path, an installer that
merges an entry into a client's file, and the guide in the package. The
guide, which the agents read, is 0562's: the server serves it. This
spec is the operator's part.

**Measured here, 2026-12-15:** a client that reads strict JSON, given
its project file with a `//` comment, a `/* */` comment, or trailing
commas, refused the file ("not a valid JSON") and dropped its servers,
while it listed the same file without them. A template with comments
therefore can't be the file pasted into every client.

## Goals

- **G1.** An entry template for the server with no path: the command
  found on the search path, `--root` relative. It can be committed and
  works with any install of the tools.
- **G2.** The same template in the three forms clients read: strict
  JSON, JSON with comments, TOML. The two forms that allow comments carry
  the common variants, commented out, each with when to use it.
- **G3.** A test that keeps the three forms in step with each other and
  with the server's options.
- **G4.** One page for the operator, "Installing and configuring
  prototools-mcp", in the manual and in the server's package, with the
  templates.

## Non-goals

- **N1. An installer.** Clients have their own command to add a server,
  and know their file's format; a tool merging an entry into a file
  while keeping every other byte would duplicate them, and write into
  the user's own files. The page says how to install (D1).
- **N2. Knowing clients.** No client's name, file location, key or own
  fields (a timeout, for instance). The page says such fields exist and
  where they go.
- **N3. The rest of the manual in the package.** The agents read the
  guide from the server (0562); the tutorials and the command lines'
  reference are the repository's and the website's.
- **N4. MCP's roots** (the client telling the server its folders). Left
  out in 0554; `--root` stays.
- **N5. The disassembler recipes' additions** (a sandbox launcher, a
  signatures helper, a pinned SDK). They wait for the downstream's
  scripts, and for their own spec if accepted.

## Specification

- **S1. The templates**, under `prototools-mcp/agents/`, each the
  entry's value only (where it goes is the client's: a key such as
  `mcpServers.prototools`, or a TOML table):
  - `prototools-mcp.json`, strict JSON, the default alone:

        {
          "command": "prototools-mcp",
          "args": ["--root", "."]
        }

  - `prototools-mcp.jsonc`, the same default, then the variants as
    comments;
  - `prototools-mcp.toml`, the same default as TOML keys, then the
    variants as comments.
- **S2. The variants**, the same in both commented forms, each a line
  that replaces `args` (or adds `env`), under a comment saying when to
  use it:
  - **a catalog of databases:** `--root . --catalog catalog.toml`;
  - **one database:** `--root . --db shop.db`, or a catalog entry's name;
  - **the store tools:** `--root . --stores`;
  - **several roots:** `--root . --root ../shared`;
  - **an absolute root,** for a client that doesn't start the server in
    the workspace: `--root /path/to/workspace`, in a file that isn't
    committed;
  - **the database from the environment:** `env` with `PROTOTOOLS_DB` or
    `PROTOTOOLS_CATALOG`.

  A variant is written as `variant NAME: WHEN` in a comment line, then
  the commented field on the next line, so that the test can read it.
- **S3. The operator's page**, `docs/manual/installing-the-server.md`,
  linked from the manual's map:
  - which form to paste where: the strict one into a client that reads
    strict JSON (a comment there loses that file's servers), the
    commented one where comments are accepted, the TOML one into a
    client that reads TOML;
  - the client's own command to add a server, where it has one;
  - the relative root: the client must start the server in the
    workspace, else use the absolute-root variant;
  - fields of a client's own (a timeout, for instance) go beside
    `command` and `args`, as that client documents them;
  - the variants, as S2 lists them;
  - for the agents: the server's `guide` tool (0562), and one line the
    workspace's own instructions may carry to point at it.

  It names no client, and links to no other page of the manual: it is
  installed alone (S4). Where it needs more, it names the server's
  `--help` or the `guide` tool.
- **S4. The package** (`nix/rust.nix`, prototools-mcp) also installs
  `share/doc/prototools-mcp/`: the page and the three templates.

## Decisions

- **D1. No installer** (N1), rather than the one first drafted: a
  binary that merged one named entry into a client's JSON file, keeping
  every other byte, with backups and `--print`. It would have cost a
  JSON scanner with spans, an invariant and its tests, to do what the
  clients' own commands do, in the user's files.
- **D2. One template, no per-client files.** Per-client templates would
  name clients (N2), and differ only in fields a client documents.
- **D3. Three forms, the variants commented.** Comments are where a
  reader learns the variants; strict JSON is what some clients load.
  The test (G3) makes three copies affordable.
- **D4. Only the operator's page in the package** (N3), rather than the
  whole manual (about 290 KB): the operator needs this page and the
  templates; the agents get their guide from the server, at its
  revision (0562).

## Alternatives considered

- **Comments in the only template.** Refused by a client that reads
  strict JSON (Background), silently for the user.
- **YAML.** No client of the downstream user reads its servers from
  YAML; a YAML template would have to be converted before every use.
- **A JSON key for comments** (`"_comment": "..."`). Clients may reject
  unknown fields, and it reads worse than a comment.

## Test plan

The tests are unit tests in `prototools-mcp/src/main.rs`, beside the
option parser (`Cli`), which the binary doesn't export; they read the
templates with `include_str!`, so a template the package installs is
the one tested.

1. `templates_agree`: the strict file parses as JSON; the commented
   file, its comments removed, parses to the same object; the TOML file
   parses to the same `command` and `args`.
2. `variants_agree`: the commented JSON and the TOML list the same
   variants, by name and value.
3. `variants_parse`: every variant's `args`, and the default's, parse
   with `Cli::try_parse_from`; every `env` names a variable the server
   reads; `command` holds no `/`.
4. `manual-links` (0561) covers the page; it holds no relative link
   (`STANDALONE` in the same script).
5. The package's build checks that `share/doc/prototools-mcp/` holds the
   page and the three templates.

## Measured outcome

- The four tests above pass (`templates_agree`, `variants_agree`,
  `variants_parse`, and one that a variant without its field is
  refused); the six variants are the same in both commented forms.
- The TOML form is read with the `toml` crate already in the lock, as a
  dev-dependency: the lock gains one edge, no package.
- `manual-links` finds the manual's 44 links resolved, and refuses a
  relative link added to the operator's page.
- The package's build checks that `share/doc/prototools-mcp/` holds the
  page and the three templates.
