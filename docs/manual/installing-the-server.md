<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# Installing and configuring prototools-mcp

This page is for the operator who sets the server up for an agent's MCP
client. It is installed with the server, beside three entry templates,
under `share/doc/prototools-mcp/`; the agent's own guide is served by the
server itself (the `guide` tool).

## The entry

An MCP client starts the server, and reads how from an entry in a file
of its own. The entry the templates hold has no path in it:

```json
{
  "command": "prototools-mcp",
  "args": ["--root", "."]
}
```

- `command` is found on the client's search path, so the entry works with
  any install of the tools, and survives an upgrade.
- `--root .` lets the server read files under the directory the client
  starts it in, the workspace. Every path a call gives is relative to it.

So the entry can be committed with the workspace.

Where the entry goes is the client's: most clients keep a JSON object of
servers (often under a key such as `mcpServers`), each server named, its
value an entry; a client that reads TOML keeps a table per server. A
client's documentation says which file and which key. Many clients also
have a command to add a server, which writes their file for you: give it
the same command and arguments.

## Which template

The templates hold the same entry, in the three forms clients read:

| file | for a client that reads |
|---|---|
| `prototools-mcp.json` | strict JSON |
| `prototools-mcp.jsonc` | JSON with comments |
| `prototools-mcp.toml` | TOML |

**A client that reads strict JSON refuses a file with a comment or a
trailing comma, and loses every server of that file,** often saying so
only in its diagnostics. Paste `prototools-mcp.json` there. The two other
forms carry the variants below, commented out, each with when to use it.

## Variants

Each replaces `args`, or adds `env`:

| variant | `args` | when |
|---|---|---|
| a catalog | `--root . --catalog catalog.toml` | several databases, the model choosing among them with `use_db` |
| one database | `--root . --db shop.db` | one database for every call (a file, or a catalog entry's name) |
| the store tools | `--root . --stores` | the model reads seriation stores, and previews commands on them |
| several roots | `--root . --root ../shared` | files under a second directory too |
| an absolute root | `--root /path/to/workspace` | the client doesn't start the server in the workspace |
| the environment | `env`: `PROTOTOOLS_CATALOG` or `PROTOTOOLS_DB` | the database chosen outside the entry |

- **A relative root needs the client to start the server in the
  workspace.** A client that starts it elsewhere needs the absolute-root
  variant, in a file that isn't committed (the path is this machine's).
- **Without `--db`, `--catalog` or their variables,** the server knows
  only protobuf's well-known types.
- `prototools-mcp --help` lists every option: the result and blob limits,
  the deadlines, the threads `findings` uses.

## A client's own fields

Beside `command`, `args` and `env`, a client may read fields of its own
in an entry: a timeout for the server's start or its calls, a working
directory, whether it is enabled. They go in the same entry, as that
client documents them. `scan`, `hints` and the store tools may take
minutes on large files: a client timeout shorter than the server's
`--long-deadline` (300 s by default) cuts them first.

## Your own pages, served beside the server's

What your agents must know about your data (what your databases lack,
your schemas' package, your command-line recipes, traps met with your
material) can be served by `guide` too, at the revision you install,
instead of a file copied into each workspace:

    "args": ["--root", ".", "--guide-dir", "/path/to/your/pages"]

- Every `*.md` file directly in the directory is a page, named after its
  file: `data.md` is `data`. `--guide-dir` repeats; `PROTOTOOLS_GUIDE_DIR`
  gives one directory.
- `#` and `##` headings make its sections. A link to a section is written
  `[text](guide:PAGE#SECTION)`, to a page of yours or of the server's
  (`guide` lists the anchors).
- `guide` lists your pages after the server's, marked `operator`, and
  the instructions name them. `about` lists the directories.
- The server doesn't start when a page can't be read, isn't UTF-8 text,
  is over 256 KiB, or takes a name already taken (the server's `agents`,
  `recipes`, `concepts`, `glossary`, or another directory's page). An
  empty directory, or a link that leads nowhere, only warns, on standard
  error.

## For the agents

The server serves its guide: `guide` lists the pages (which tool for
which question, recipes, pitfalls, concepts, glossary) and returns one,
at the server's version. The server's instructions point the model at
it when the client connects. A workspace's own instructions to its
agents may say it too, in one line:

    For protobuf work with prototools-mcp, call its `guide` tool first.
