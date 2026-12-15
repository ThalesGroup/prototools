<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# Environment variables

## Read by the tools

- `PROTOTOOLS_DB`: the database when `--db` is not given: a catalog
  entry's name or a path. prototext, protolens, `protoback instantiate`
  and the server.
- `PROTOTEXT_DESCRIPTOR_SET`: `PROTOTOOLS_DB`'s former name, read when
  it is unset.
- `PROTOTOOLS_CATALOG`: the catalog of databases whose names `--db`
  takes, in every tool; the server's `--catalog` when not given.
- `PROTOTOOLS_GUIDE_DIR`: the server's `--guide-dir` when not given: a
  directory of the operator's pages, which `guide` serves beside the
  server's own.
- `PROTOTEXT_PROTO_ROOT`: protolens' `-I, --import-root`, the `.proto`
  files the interface opens beside a field.
- `PROTOTEXT_MIN_SCORE`: prototext's `--min-score`, the lowest score an
  inferred type may have.
- `PROTOBACK_PROFILE_PATH`: where protoback's `--profile` looks, after
  the current directory and before the built-in profiles.
- `PROTOBACK_PYTHON`: the Python interpreter of protoback's
  `--fdp-plugin`.
- `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL`: the committer of what
  git-seriate writes, else git's `user.name` and `user.email`. A dry run
  needs none.

## For packaging

Each tool prints its shell completion script, or writes its man pages,
when one of these is set, then exits:

| tool | completion (`bash`, `zsh`, `fish`) | man pages (a directory) |
|---|---|---|
| prototext | `PROTOTEXT_COMPLETE` | `PROTOTEXT_GEN_MAN` |
| protoscan | `PROTOSCAN_COMPLETE` | `PROTOSCAN_GEN_MAN` |
| protoback | `PROTOBACK_COMPLETE` | `PROTOBACK_GEN_MAN` |
| protolens | `PROTOLENS_COMPLETE` | `PROTOLENS_GEN_MAN` |
| git-seriate | `GIT_SERIATE_COMPLETE` | `GIT_SERIATE_GEN_MAN` |
| git-seriate-fdp | `GIT_SERIATE_FDP_COMPLETE` | `GIT_SERIATE_FDP_GEN_MAN` |
| prototools-mcp | | `PROTOTOOLS_MCP_GEN_MAN` |
