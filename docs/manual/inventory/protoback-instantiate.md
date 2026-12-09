# `protoback instantiate`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `protoback instantiate`

Generate pseudo-random binary protobuf instances from a .desc FileDescriptorSet.

Help: `-h` 24 lines, `--help` 41 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `descriptor_set` | `--descriptor-set` |  | `DESCRIPTOR_SET` |  |  |  |  | Path to the .desc FileDescriptorSet to load. [env: PROTOTEXT_DESCRIPTOR_SET] |
| `descriptor_deprecated` | `--descriptor` |  | `DESCRIPTOR_DEPRECATED` |  |  |  | hidden | Deprecated alias for --descriptor-set. |
| `output_root` | `-O`, `--output-root` |  | `OUTPUT_ROOT` |  |  |  |  | Root directory for output files (default: current directory). |
| `seed` | `--seed` |  | `SEED` | `0` |  |  |  | PRNG seed (default: 0). |
| `max_depth` | `--max-depth` |  | `MAX_DEPTH` | `4` |  |  |  | Maximum recursion depth for nested messages (default: 4). |
| `max_repeated` | `--max-repeated` |  | `MAX_REPEATED` | `3` |  |  |  | Maximum number of elements for repeated fields (default: 3). |
| `quiet` | `-q`, `--quiet` |  |  | `false` |  |  |  | Suppress per-file progress messages. |
| `fqdns` | `position 1` |  | `FQDNS` |  |  |  | required, repeatable, several |  |

