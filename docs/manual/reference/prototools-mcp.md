# `prototools-mcp`

Generated from the parser and the page's extras by its reference test (spec 0556 S7); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

```text
prototools-mcp [OPTIONS]
```

An MCP server for agents reverse-engineering protobuf in binaries: guess a blob's type, decode it, describe a type, map an ELF address to file bytes, and list the nodes another type fits better. It speaks MCP over stdio; an MCP client starts it

## Options

- `-d, --db FILE`: The database a call without `db` uses until use_db chooses another: a catalog entry's name, a descriptor set with its scoring graph, as protoback builds one, or a directory as `protoback --db-out` writes it. Else PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET; without any, none when a catalog is given, else the built-in well-known types (environment `PROTOTOOLS_DB`)
- `--catalog FILE`: The catalog of databases: a TOML file of `[db.NAME]` tables, each with a `path` (relative to the file's directory) and an optional one-line `description`. A call's `db`, use_db and --db take its names (environment `PROTOTOOLS_CATALOG`)
- `--root DIR`: A directory the server may read files from, repeatable; the working directory when none is given. A relative one is relative to the working directory. Paths outside are refused, symlinks followed
- `--max-blob BYTES`: The largest blob read, in bytes (default `67108864`)
- `--max-result BYTES`: The largest result, in bytes of JSON; past it, lists are cut and say so, and decode and findings continue with a cursor (default `65536`)
- `--deadline SECONDS`: Seconds a call may take, but for the long tools' (default `10`)
- `--long-deadline SECONDS`: Seconds a call of scan, hints or a store tool may take. These run on a thread of their own, one at a time, so that none holds the other tools' calls (default `300`)
- `--stores`: List the store tools too: read a seriation store under the roots, and preview what a command would change in it. Without it, they are not offered, and cost no context
- `--guide-dir DIR`: A directory of the operator's pages, repeatable: every `*.md` file directly in it is a page `guide` serves beside the server's own, named after its file. Read at start; a page that can't be read, or a name taken twice, stops the server (environment `PROTOTOOLS_GUIDE_DIR`)
- `-j, --jobs N`: Threads for findings' sweep; every available CPU by default

## Description

An MCP client starts the server and speaks to it over standard input and output; a person rarely runs it by hand. Its tools are listed in the manual's reference, `prototools-mcp-tools.md`.

- Paths a call names are relative to the first `--root`, and must lie under one of the roots once symbolic links are followed.
- A call without `db` uses the session's database: the one `use_db` chose, else `--db`. With a catalog and neither, the call fails, listing the catalog's entries.
- `scan`, `hints` and the store tools run on a thread of their own, under `--long-deadline`; the others under `--deadline`.
- The store tools are listed only with `--stores`. Every one that previews a command runs it as a dry run: the server writes nothing.

## Exit status

- `0`: the session ended.
- `1`: a failure at start (a `--db` or a catalog that can't be read, a root that doesn't exist) or while serving.
- `2`: a usage error.

## Environment

- `PROTOTOOLS_DB`: the database when `--db` is not given. `PROTOTEXT_DESCRIPTOR_SET`, its former name, is read when it is unset.
- `PROTOTOOLS_CATALOG`: the catalog when `--catalog` is not given.
- `PROTOTOOLS_MCP_GEN_MAN`: a directory: write this man page there and exit.

## Examples

### What an MCP client runs, with a catalog and two roots

```sh
prototools-mcp --catalog dbs/catalog.toml --root work --root /srv/firmware
```

### With the store tools, and more time for the long ones

```sh
prototools-mcp --db app.desc --root work --stores --long-deadline 600
```

## See also

prototext(1), protoscan(1), protolens(1), git-seriate-fdp(1)
