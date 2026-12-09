# `protoscan`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `protoscan`

Find the protobuf descriptors embedded in a binary

Help: `-h` 15 lines, `--help` 41 lines; spec numbers in `--help`: 1.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `file` | `position 1` |  | `FILE` |  |  |  | required | The binary to scan |
| `proto_out` | `--proto-out` | `--proto_out` | `DIR` |  |  |  |  | Write each descriptor found under DIR, as <name>.pb |
| `inflate` | `--inflate` |  |  | `false` |  |  |  | Look into zip and gzip members too, nested up to 3 deep |
| `max_member` | `--max-member` |  | `MIB` | `256` |  |  |  | With --inflate, the most one member may inflate to, in MiB: a larger one is skipped (`member-limit`). Memory follows it |
| `max_total` | `--max-total` |  | `MIB` | `1024` |  |  |  | With --inflate, the most the input may inflate to in all, in MiB: past it, members are skipped (`input-limit`). Time follows it |
| `origin` | `--origin` |  |  | `false` |  |  |  | Print where each descriptor was found: NAME, a tab, its origin |

