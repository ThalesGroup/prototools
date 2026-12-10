# prototools-mcp: the man page's extras

## Description

An MCP client starts the server and speaks to it over standard input and
output; a person rarely runs it by hand. Its tools are listed in the
manual's reference, `prototools-mcp-tools.md`.

- Paths a call names are relative to the first `--root`, and must lie
  under one of the roots once symbolic links are followed.
- A call without `db` uses the session's database: the one `use_db`
  chose, else `--db`. With a catalog and neither, the call fails,
  listing the catalog's entries.
- `scan`, `hints` and the store tools run on a thread of their own,
  under `--long-deadline`; the others under `--deadline`.
- The store tools are listed only with `--stores`. Every one that
  previews a command runs it as a dry run: the server writes nothing.

## Exit status

- `0`: the session ended.
- `1`: a failure at start (a `--db` or a catalog that can't be read, a
  root that doesn't exist) or while serving.
- `2`: a usage error.

## Environment

- `PROTOTOOLS_DB`: the database when `--db` is not given.
  `PROTOTEXT_DESCRIPTOR_SET`, its former name, is read when it is
  unset.
- `PROTOTOOLS_CATALOG`: the catalog when `--catalog` is not given.
- `PROTOTOOLS_MCP_GEN_MAN`: a directory: write this man page there and
  exit.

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
