# `prototext`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `prototext`

Lossless protobuf ↔ enhanced-textproto converter

Help: `-h` 37 lines, `--help` 66 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `descriptor` | `-d`, `--db` |  | `FILE` |  |  | `PROTOTOOLS_DB` | global | The database: a FileDescriptorSet for type lookup and scoring |
| `descriptor_set_old` | `--descriptor-set` |  | `FILE` |  |  |  | global, hidden | Former spelling of --db (spec 0553 C7) |
| `descriptor_old` | `--descriptor` |  | `FILE` |  |  |  | global, hidden | Former spelling of --db (spec 0553 C7) |
| `output` | `-o`, `--output` |  | `FILE` |  |  |  | global | Write output to FILE, `-` for stdout (single input only; exclusive with --out-dir) |
| `output_root` | `-O`, `--out-dir` |  | `DIR` |  |  |  | global | Write output files under DIR, mirroring the input tree (exclusive with --output and --in-place) |
| `output_root_old` | `--output-root` |  | `DIR` |  |  |  | global, hidden | Former spelling of --out-dir (spec 0553 C7) |
| `input_root` | `--in-dir` |  | `DIR` |  |  |  | global | Resolve positional paths and globs relative to DIR. Absolute positional paths are an error when set |
| `input_root_old` | `-I`, `--input-root` |  | `DIR` |  |  |  | global, hidden | Former spelling of --in-dir (spec 0553 C7) |
| `quiet` | `-q`, `--quiet` |  |  | `false` |  |  | global | Say less on stderr: no progress, notes or warnings. Errors, a warning --strict turns into the failure, and deprecation lines are always printed |

## `prototext decode`

Decode binary protobuf to prototext

Help: `-h` 31 lines, `--help` 83 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `type` | `-t`, `--type` |  | `NAME` |  |  |  |  | Decode as this fully-qualified message type |
| `raw` | `--raw` |  |  | `false` |  |  |  | Decode without a schema: render raw field numbers and wire types. Does not require --db. Mutually exclusive with --type |
| `in_place` | `-i`, `--in-place` |  |  | `false` |  |  |  | Rewrite each input file in place (exclusive with --out-dir). Files are read fully before writing |
| `assume_binary` | `--assume-binary` |  |  | `false` |  |  |  | Treat PATH arguments as raw binary protobuf; skip #@ prototext auto-detection on the input files |
| `no_annotations` | `--no-annotations` |  |  | `false` |  |  |  | Suppress inline wire-type/field-number comments. Output will not round-trip losslessly without them |
| `detailed_score` | `--detailed-score` |  |  | `false` |  |  |  | Add individual score dimensions (matched, unknown, out_of_range, non_canonical, mismatches, truncated, packing) to the ambiguous-type warning YAML. Only effective when type inference is ambiguous |
| `no_expand_any` | `--no-expand-any` |  |  | `false` |  |  |  | Suppress google.protobuf.Any expansion; render value as raw bytes |
| `no_packing_penalty` | `--no-packing-penalty` |  |  | `false` |  |  |  | Do not charge records whose packing contradicts the schema's declaration. By default such a record scores net zero, which is right when blobs and schemas come from the same build; turn it off for a corpus whose writers ignore the declaration |
| `no_expand_message_set` | `--no-expand-message-set` |  |  | `false` |  |  |  | Suppress inline expansion of MessageSet groups. Independent of --no-expand-any |
| `hide_unknown_fields` | `--hide-unknown-fields` |  |  | `false` |  |  |  | Suppress fields absent from the schema (unknown fields, wire-type mismatches). Has no effect in --raw mode. With --no-annotations, restores protoc-compatible output |
| `min_score` | `--min-score` |  | `N` | `0` |  | `PROTOTEXT_MIN_SCORE` |  | The lowest score an inferred type may have and still be used : an integer, negative allowed, or `any` for no floor. Below it, the file is reported like an ambiguous one rather than decoded. Only applicable when auto-inferring the type |
| `strict` | `--strict` |  |  | `false` |  |  |  | Fail when the type can't be inferred (ambiguous, or below --min-score): exit 3 instead of 0. Without it, such an input is a warning: its report on stderr, nothing on stdout, exit 0. A script tests the exit code under --strict, not an empty stdout. Only when the type is inferred (no --type, a database with a scoring graph) |
| `types` | `--candidates` |  | `GLOB` |  |  |  | repeatable | Rank only types whose full name matches GLOB (`foo.bar.*`, `*.Config`; `*` any run of characters, `?` one), repeatable. A verdict is then one among these types only |
| `files` | `--candidate-files` |  | `GLOB` |  |  |  | repeatable | Rank only types defined in a file whose name matches GLOB (`foo/bar/*.proto`), repeatable; with --candidates, a type matching either is a candidate |
| `field` | `--field` |  | `PATH` |  |  |  |  | Decode only this field, a path of field numbers (`3[2]/1`; `3` is `3[0]`), as its own type: what FILE@START..END --type T prints for its payload. One binary input file |
| `paths` | `position 1` |  | `PATH` |  |  |  | repeatable, several | Input files, glob patterns, or directories (recursive), or a file's byte range, FILE@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: FILE@gzip@16!0..12; zip, gzip, zstd, brotli, snappy, class and py layers. When absent, reads from stdin |

## `prototext encode`

Encode prototext to binary protobuf

Help: `-h` 15 lines, `--help` 35 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `in_place` | `-i`, `--in-place` |  |  | `false` |  |  |  | Rewrite each input file in place (exclusive with --out-dir). Files are read fully before writing |
| `paths` | `position 1` |  | `PATH` |  |  |  | repeatable, several | Input files, glob patterns, or directories (recursive). When absent, reads from stdin |

## `prototext list-schemas`

Score input(s) against the DB and list candidate types, score-descending

Help: `-h` 23 lines, `--help` 56 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `top` | `--top` |  | `N` |  |  |  |  | Print only the top N entries (score-descending, ties broken by FQDN). When absent or 0, only entries tying at the highest score are printed |
| `assume_binary` | `--assume-binary` |  |  | `false` |  |  |  | Treat PATH arguments as raw binary protobuf; skip #@ prototext auto-detection on the input files |
| `detailed_score` | `--detailed-score` |  |  | `false` |  |  |  | Add individual score dimensions (matched, unknown, out_of_range, non_canonical, mismatches, truncated, packing) alongside the consolidated score for each type |
| `no_expand_any` | `--no-expand-any` |  |  | `false` |  |  |  | Suppress google.protobuf.Any expansion; score value as plain bytes |
| `no_packing_penalty` | `--no-packing-penalty` |  |  | `false` |  |  |  | Do not charge records whose packing contradicts the schema's declaration. By default such a record scores net zero, which is right when blobs and schemas come from the same build; turn it off for a corpus whose writers ignore the declaration |
| `types` | `--candidates` |  | `GLOB` |  |  |  | repeatable | Rank only types whose full name matches GLOB (`foo.bar.*`, `*.Config`; `*` any run of characters, `?` one), repeatable. A verdict is then one among these types only |
| `files` | `--candidate-files` |  | `GLOB` |  |  |  | repeatable | Rank only types defined in a file whose name matches GLOB (`foo/bar/*.proto`), repeatable; with --candidates, a type matching either is a candidate |
| `paths` | `position 1` |  | `PATH` |  |  |  | repeatable, several | Input files, glob patterns, or directories (recursive), or a file's byte range, FILE@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: FILE@gzip@16!0..12; zip, gzip, zstd, brotli, snappy, class and py layers. When absent, reads from stdin |

## `prototext score`

Score input(s) against a known schema type and report the match breakdown

Help: `-h` 20 lines, `--help` 47 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `type` | `-t`, `--type` |  | `NAME` |  |  |  | required | Required. Fully-qualified root message type name |
| `assume_binary` | `--assume-binary` |  |  | `false` |  |  |  | Treat PATH arguments as raw binary protobuf; skip #@ prototext auto-detection on the input files |
| `no_expand_any` | `--no-expand-any` |  |  | `false` |  |  |  | Suppress google.protobuf.Any expansion; score value as plain bytes |
| `no_packing_penalty` | `--no-packing-penalty` |  |  | `false` |  |  |  | Do not charge records whose packing contradicts the schema's declaration. By default such a record scores net zero, which is right when blobs and schemas come from the same build; turn it off for a corpus whose writers ignore the declaration |
| `paths` | `position 1` |  | `PATH` |  |  |  | repeatable, several | Input files, glob patterns, or directories (recursive), or a file's byte range, FILE@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: FILE@gzip@16!0..12; zip, gzip, zstd, brotli, snappy, class and py layers. When absent, reads from stdin |

## `prototext is-canonical`

Report, per file, whether the blob is canonically encoded: a `canonical`/`anomalous` verdict and, when anomalous, each anomaly kind and its count. Exit 0 if all files are canonical, 1 if any is anomalous, 2 on an operational error

Help: `-h` 16 lines, `--help` 38 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `type` | `-t`, `--type` |  | `NAME` |  |  |  |  | Decode as this fully-qualified message type. Without it, the type is inferred when a DB-backed descriptor is present, else the blob is read raw (wire-level anomalies only) |
| `assume_binary` | `--assume-binary` |  |  | `false` |  |  |  | Treat PATH arguments as raw binary protobuf; skip #@ prototext auto-detection on the input files |
| `paths` | `position 1` |  | `PATH` |  |  |  | repeatable, several | Input files, glob patterns, or directories (recursive), or a file's byte range, FILE@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: FILE@gzip@16!0..12; zip, gzip, zstd, brotli, snappy, class and py layers. When absent, reads from stdin |

