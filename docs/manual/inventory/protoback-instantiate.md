# `protoback instantiate`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `protoback instantiate`

Generate pseudo-random binary protobuf instances of message types

Help: `-h` 16 lines, `--help` 42 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `db` | `-d`, `--db` |  | `FILE` |  |  | `PROTOTOOLS_DB` |  | The database to draw from: a FileDescriptorSet, or a directory as `protoback --db-out` writes it. Else PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET |
| `descriptor_set_old` | `--descriptor-set` |  | `FILE` |  |  |  | hidden | Former spelling of --db |
| `descriptor_old` | `--descriptor` |  | `FILE` |  |  |  | hidden | Former spelling of --db |
| `output_root` | `-O`, `--out-dir` |  | `DIR` |  |  |  |  | Directory the instances are written under (default: the current directory) |
| `output_root_old` | `--output-root` |  | `DIR` |  |  |  | hidden | Former spelling of --out-dir |
| `rng_seed` | `--rng-seed` |  | `N` |  |  |  |  | The pseudo-random generator's seed |
| `seed_old` | `--seed` |  | `N` |  |  |  | hidden | Former spelling of --rng-seed |
| `max_depth` | `--max-depth` |  | `N` | `4` |  |  |  | Maximum recursion depth for nested messages |
| `max_repeated` | `--max-repeated` |  | `N` | `3` |  |  |  | Maximum number of elements for repeated fields |
| `quiet` | `-q`, `--quiet` |  |  | `false` |  |  |  | Say less on stderr: no progress, notes or warnings, and no paths on stdout. Errors and deprecation lines are always printed |
| `fqdns` | `position 1` |  | `TYPE` |  |  |  | required, repeatable, several | The message types to instantiate, fully qualified (leading dot optional) |

