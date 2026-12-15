# `prototools-mcp`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `prototools-mcp`

An MCP server for agents reverse-engineering protobuf in binaries: guess a blob's type, decode it, describe a type, map an ELF address to file bytes, and list the nodes another type fits better. It speaks MCP over stdio; an MCP client starts it

Help: `-h` 17 lines, `--help` 54 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `descriptor_set` | `-d`, `--db` |  | `FILE` |  |  | `PROTOTOOLS_DB` |  | The database a call without `db` uses until use_db chooses another: a catalog entry's name, a descriptor set with its scoring graph, as protoback builds one, or a directory as `protoback --db-out` writes it. Else PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET; without any, none when a catalog is given, else the built-in well-known types |
| `catalog` | `--catalog` |  | `FILE` |  |  | `PROTOTOOLS_CATALOG` |  | The catalog of databases: a TOML file of `[db.NAME]` tables, each with a `path` (relative to the file's directory) and an optional one-line `description`. A call's `db`, use_db and --db take its names |
| `descriptor_set_old` | `--descriptor-set` |  | `FILE` |  |  |  | hidden | Former spelling of --db |
| `roots` | `--root` |  | `DIR` |  |  |  | repeatable | A directory the server may read files from, repeatable; the working directory when none is given. A relative one is relative to the working directory. Paths outside are refused, symlinks followed |
| `max_blob` | `--max-blob` |  | `BYTES` | `67108864` |  |  |  | The largest blob read, in bytes |
| `max_result` | `--max-result` |  | `BYTES` | `65536` |  |  |  | The largest result, in bytes of JSON; past it, lists are cut and say so, and decode and findings continue with a cursor |
| `deadline` | `--deadline` |  | `SECONDS` | `10` |  |  |  | Seconds a call may take, but for the long tools' |
| `long_deadline` | `--long-deadline` |  | `SECONDS` | `300` |  |  |  | Seconds a call of scan, hints or a store tool may take. These run on a thread of their own, one at a time, so that none holds the other tools' calls |
| `stores` | `--stores` |  |  | `false` |  |  |  | List the store tools too: read a seriation store under the roots, and preview what a command would change in it. Without it, they are not offered, and cost no context |
| `guide_dirs` | `--guide-dir` |  | `DIR` |  |  | `PROTOTOOLS_GUIDE_DIR` | repeatable | A directory of the operator's pages, repeatable: every `*.md` file directly in it is a page `guide` serves beside the server's own, named after its file. Read at start; a page that can't be read, or a name taken twice, stops the server |
| `jobs` | `-j`, `--jobs` |  | `N` |  |  |  |  | Threads for findings' sweep; every available CPU by default |

