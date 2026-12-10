# prototext: the man page's extras

## Exit status

- `0`: success, a closed standard output included; for `decode`, also
  when no type could be inferred (the bytes are then shown without one).
- `1`: a failure: an input or a database that can't be read; for
  `is-canonical`, an anomalous input.
- `2`: a usage error; for `is-canonical`, any error.
- `3`: `decode --strict` when no single type is clear.

## Environment

- `PROTOTOOLS_DB`: the database when `--db` is not given; a catalog
  entry's name or a path. `PROTOTEXT_DESCRIPTOR_SET`, its former name,
  is read when it is unset.
- `PROTOTOOLS_CATALOG`: the catalog file whose names `--db` takes.
- `PROTOTEXT_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print
  that shell's completion script and exit.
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
