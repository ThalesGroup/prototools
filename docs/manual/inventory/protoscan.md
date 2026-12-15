# `protoscan`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `protoscan`

Find the protobuf descriptors embedded in a binary

Help: `-h` 17 lines, `--help` 49 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `file` | `position 1` |  | `FILE` |  |  |  | required | The binary to scan; `-` reads standard input |
| `out_dir` | `-O`, `--out-dir` |  | `DIR` |  |  |  |  | Write each descriptor found under DIR, as <name>.pb, and the index (--origins-out) |
| `proto_out_old` | `--proto-out` |  | `DIR` |  |  |  | hidden | Former spelling of --out-dir |
| `proto_out_older` | `--proto_out` |  | `DIR` |  |  |  | hidden | Former spelling of --out-dir |
| `origins_out` | `--origins-out` |  | `FILE` |  |  |  |  | With --out-dir, write the index to FILE (by default DIR/origins.tsv): one line per descriptor found, in scan order, with no header, its name, its origin and the file it is in under DIR, tab-separated; a tab, a newline or a backslash in a name or an origin written `\t`, `\n`, `\\`. Given, it also stops the listing on stdout, which --out-dir drops at 1.0 |
| `inflate` | `--inflate` |  |  | `false` |  |  |  | Look into zip, gzip and zstd members, Java class files and Python modules (`*.py` in an archive, read for their literals) too, nested up to 3 deep |
| `max_member` | `--max-member` |  | `MIB` | `256` |  |  |  | With --inflate, the most one member may inflate to, in MiB: a larger one is skipped (`member-limit`). Memory follows it |
| `max_total` | `--max-total` |  | `MIB` | `1024` |  |  |  | With --inflate, the most the input may inflate to in all, in MiB: past it, members are skipped (`input-limit`). Time follows it |
| `origin` | `--origin` |  |  | `false` |  |  |  | Print where each descriptor was found: NAME, a tab, its origin |
| `quiet` | `-q`, `--quiet` |  |  | `false` |  |  |  | Say less on stderr: no members skipped, no members line. Errors and deprecation lines are always printed |

