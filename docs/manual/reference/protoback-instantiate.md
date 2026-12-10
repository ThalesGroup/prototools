# `protoback instantiate`

Generated from the parser and the page's extras by its reference test (spec 0556 S7); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

```text
protoback instantiate [OPTIONS] <TYPE>...
```

Generate pseudo-random binary protobuf instances of message types.

For each TYPE, writes one instance to <out-dir>/<type-with-dots-as-slashes>.pb and prints its path, unless -q.

Exit status: 0 when every instance was written; 1 when the database can't be read, a type isn't in it, or a file can't be written; 2 for a usage error.

## Options

- `-d, --db FILE`: The database to draw from: a FileDescriptorSet, or a directory as `protoback --db-out` writes it. Else PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET (environment `PROTOTOOLS_DB`)
- `-O, --out-dir DIR`: Directory the instances are written under (default: the current directory)
- `--rng-seed N`: The pseudo-random generator's seed
- `--max-depth N`: Maximum recursion depth for nested messages (default `4`)
- `--max-repeated N`: Maximum number of elements for repeated fields (default `3`)
- `-q, --quiet`: Say less on stderr: no progress, notes or warnings, and no paths on stdout. Errors and deprecation lines are always printed
- `TYPE`: The message types to instantiate, fully qualified (leading dot optional)

## Environment

- `PROTOTOOLS_DB`: the database when `--db` is not given. `PROTOTEXT_DESCRIPTOR_SET`, its former name, is read when it is unset.

## Examples

### Two instances, reproducibly

```sh
protoback instantiate --db app.desc --rng-seed 42 -O out/ google.type.PostalAddress google.protobuf.Timestamp
```

## See also

protoback(1), prototext(1)
