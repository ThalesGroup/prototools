# `prototext`

Generated from the parser and the page's extras by its reference test (spec 0556 S7); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

```text
prototext [OPTIONS] <COMMAND>
```

Convert between binary protobuf and protoc-style text (enhanced textproto).

Three guarantees:

Schema-aware: supply a compiled descriptor and a root message type to get field names, proto types, and enum values.  A schema is never required; without one every field is decoded by wire type and field number.

Lossless round-trip: binary → text → binary is byte-for-byte identical for any input — well-formed, non-canonical, or malformed.

protoc-compatible: for canonical protobuf messages the text output is identical to protoc --decode.

Enable shell completion: bash:  source <(PROTOTEXT_COMPLETE=bash prototext) zsh:   source <(PROTOTEXT_COMPLETE=zsh prototext) fish:  PROTOTEXT_COMPLETE=fish prototext | source

## Options

- `-d, --db FILE`: The database: a FileDescriptorSet for type lookup and scoring.

  The file may be a raw binary FileDescriptorSet, a #@ prototext-format FileDescriptorSet, or a single FileDescriptorProto.  If a sibling <stem>/hopcroft.rkyv file exists it is loaded automatically and enables scoring and auto-inference.

  Resolution order: (1) this option, (2) PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET, (3) the built-in google.protobuf.* types. (environment `PROTOTOOLS_DB`)
- `-o, --output FILE`: Write output to FILE, `-` for stdout (single input only; exclusive with --out-dir)
- `-O, --out-dir DIR`: Write output files under DIR, mirroring the input tree (exclusive with --output and --in-place)
- `--in-dir DIR`: Resolve positional paths and globs relative to DIR. Absolute positional paths are an error when set
- `-q, --quiet`: Say less on stderr: no progress, notes or warnings. Errors, a warning --strict turns into the failure, and deprecation lines are always printed

## `prototext decode`

```text
prototext decode [OPTIONS] [PATH]...
```

Decode binary protobuf to prototext.

For scripts, the Python package prototext_codec_lib has decode_fields(): the fields of a decode as Python values (int, bytes, str), with their paths and offsets, no text to parse.

### Options

- `-t, --type NAME`: Decode as this fully-qualified message type
- `--raw`: Decode without a schema: render raw field numbers and wire types. Does not require --db.  Mutually exclusive with --type
- `-i, --in-place`: Rewrite each input file in place (exclusive with --out-dir). Files are read fully before writing
- `--assume-binary`: Treat PATH arguments as raw binary protobuf; skip #@ prototext auto-detection on the input files
- `--no-annotations`: Suppress inline wire-type/field-number comments. Output will not round-trip losslessly without them
- `--detailed-score`: Add individual score dimensions (matched, unknown, out_of_range, non_canonical, mismatches, truncated, packing) to the ambiguous-type warning YAML. Only effective when type inference is ambiguous
- `--no-expand-any`: Suppress google.protobuf.Any expansion; render value as raw bytes
- `--no-packing-penalty`: Do not charge records whose packing contradicts the schema's declaration. By default such a record scores net zero, which is right when blobs and schemas come from the same build; turn it off for a corpus whose writers ignore the declaration
- `--no-expand-message-set`: Suppress inline expansion of MessageSet groups. Independent of --no-expand-any
- `--hide-unknown-fields`: Suppress fields absent from the schema (unknown fields, wire-type mismatches). Has no effect in --raw mode. With --no-annotations, restores protoc-compatible output
- `--min-score N`: The lowest score an inferred type may have and still be used : an integer, negative allowed, or `any` for no floor. Below it, the file is reported like an ambiguous one rather than decoded. Only applicable when auto-inferring the type (default `0`; environment `PROTOTEXT_MIN_SCORE`)
- `--strict`: Fail when the type can't be inferred (ambiguous, or below --min-score): exit 3 instead of 0. Without it, such an input is a warning: its report on stderr, nothing on stdout, exit 0. A script tests the exit code under --strict, not an empty stdout. Only when the type is inferred (no --type, a database with a scoring graph)
- `--candidates GLOB`: Rank only types whose full name matches GLOB (`foo.bar.*`, `*.Config`; `*` any run of characters, `?` one), repeatable. A verdict is then one among these types only
- `--candidate-files GLOB`: Rank only types defined in a file whose name matches GLOB (`foo/bar/*.proto`), repeatable; with --candidates, a type matching either is a candidate
- `--field PATH`: Decode only this field, a path of field numbers (`3[2]/1`; `3` is `3[0]`), as its own type: what FILE@START..END --type T prints for its payload. One binary input file
- `PATH`: Input files, glob patterns, or directories (recursive), or a file's byte range, FILE@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: FILE@gzip@16!0..12; zip, gzip, zstd, brotli, snappy, class and py layers. When absent, reads from stdin

## `prototext encode`

```text
prototext encode [OPTIONS] [PATH]...
```

Encode prototext to binary protobuf

### Options

- `-i, --in-place`: Rewrite each input file in place (exclusive with --out-dir). Files are read fully before writing
- `PATH`: Input files, glob patterns, or directories (recursive). When absent, reads from stdin

## `prototext list-schemas`

```text
prototext list-schemas [OPTIONS] [PATH]...
```

Score input(s) against the DB and list candidate types, score-descending.

Requires a DB-backed descriptor (hopcroft.rkyv must be present).

### Options

- `--top N`: Print only the top N entries (score-descending, ties broken by FQDN). When absent or 0, only entries tying at the highest score are printed
- `--assume-binary`: Treat PATH arguments as raw binary protobuf; skip #@ prototext auto-detection on the input files
- `--detailed-score`: Add individual score dimensions (matched, unknown, out_of_range, non_canonical, mismatches, truncated, packing) alongside the consolidated score for each type
- `--no-expand-any`: Suppress google.protobuf.Any expansion; score value as plain bytes
- `--no-packing-penalty`: Do not charge records whose packing contradicts the schema's declaration. By default such a record scores net zero, which is right when blobs and schemas come from the same build; turn it off for a corpus whose writers ignore the declaration
- `--candidates GLOB`: Rank only types whose full name matches GLOB (`foo.bar.*`, `*.Config`; `*` any run of characters, `?` one), repeatable. A verdict is then one among these types only
- `--candidate-files GLOB`: Rank only types defined in a file whose name matches GLOB (`foo/bar/*.proto`), repeatable; with --candidates, a type matching either is a candidate
- `PATH`: Input files, glob patterns, or directories (recursive), or a file's byte range, FILE@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: FILE@gzip@16!0..12; zip, gzip, zstd, brotli, snappy, class and py layers. When absent, reads from stdin

## `prototext score`

```text
prototext score [OPTIONS] --type <NAME> [PATH]...
```

Score input(s) against a known schema type and report the match breakdown.

Requires a DB-backed descriptor (hopcroft.rkyv must be present).

### Options

- `-t, --type NAME`: Required. Fully-qualified root message type name
- `--assume-binary`: Treat PATH arguments as raw binary protobuf; skip #@ prototext auto-detection on the input files
- `--no-expand-any`: Suppress google.protobuf.Any expansion; score value as plain bytes
- `--no-packing-penalty`: Do not charge records whose packing contradicts the schema's declaration. By default such a record scores net zero, which is right when blobs and schemas come from the same build; turn it off for a corpus whose writers ignore the declaration
- `PATH`: Input files, glob patterns, or directories (recursive), or a file's byte range, FILE@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: FILE@gzip@16!0..12; zip, gzip, zstd, brotli, snappy, class and py layers. When absent, reads from stdin

## `prototext is-canonical`

```text
prototext is-canonical [OPTIONS] [PATH]...
```

Report, per file, whether the blob is canonically encoded: a `canonical`/`anomalous` verdict and, when anomalous, each anomaly kind and its count. Exit 0 if all files are canonical, 1 if any is anomalous, 2 on an operational error

### Options

- `-t, --type NAME`: Decode as this fully-qualified message type. Without it, the type is inferred when a DB-backed descriptor is present, else the blob is read raw (wire-level anomalies only)
- `--assume-binary`: Treat PATH arguments as raw binary protobuf; skip #@ prototext auto-detection on the input files
- `PATH`: Input files, glob patterns, or directories (recursive), or a file's byte range, FILE@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: FILE@gzip@16!0..12; zip, gzip, zstd, brotli, snappy, class and py layers. When absent, reads from stdin

## Exit status

- `0`: success, a closed standard output included; for `decode`, also when no type could be inferred (the bytes are then shown without one).
- `1`: a failure: an input or a database that can't be read; for `is-canonical`, an anomalous input.
- `2`: a usage error; for `is-canonical`, any error.
- `3`: `decode --strict` when no single type is clear.

## Environment

- `PROTOTOOLS_DB`: the database when `--db` is not given; a catalog entry's name or a path. `PROTOTEXT_DESCRIPTOR_SET`, its former name, is read when it is unset.
- `PROTOTOOLS_CATALOG`: the catalog file whose names `--db` takes.
- `PROTOTEXT_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print that shell's completion script and exit.
- `PROTOTEXT_GEN_MAN`: a directory: write this man page there and exit.

## Examples

### Decode a binary message without a schema

```sh
prototext decode --raw message.binpb
```

### Guess its type, then decode it as that type

```sh
prototext --db app.desc list-schemas message.binpb
prototext --db app.desc decode --type pkg.MyMessage message.binpb
```

### Decode a byte range of a file

```sh
prototext --db app.desc decode program.bin@4096..4352
```

### Decode for protoc: no annotations, no unknown fields

```sh
prototext --db app.desc decode --type pkg.MyMessage --no-annotations --hide-unknown-fields message.binpb
```

### Encode the text back to binary

```sh
prototext encode message.pb -o message.binpb
```

### Enable bash completion

```sh
source <(PROTOTEXT_COMPLETE=bash prototext)
```

## See also

protoscan(1), protoback(1), protolens(1), protoc(1)
