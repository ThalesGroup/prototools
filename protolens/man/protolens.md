# protolens: the man page's extras

## Exit status

- `0`: success, a closed standard output included.
- `1`: a failure: an input that can't be read, a path that doesn't
  resolve, no scoring graph where `findings` needs one.
- `2`: a usage error.

## Environment

- `PROTOTOOLS_DB`: the database when `--db` is not given; a catalog
  entry's name or a path. `PROTOTEXT_DESCRIPTOR_SET`, its former name,
  is read when it is unset.
- `PROTOTOOLS_CATALOG`: the catalog file whose names `--db` takes.
- `PROTOLENS_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print
  that shell's completion script and exit.
- `PROTOLENS_GEN_MAN`: a directory: write this man page there and exit.

## Examples

### Open a blob in the interface, its type guessed

```sh
protolens --db app.desc message.binpb
```

### Export one node, by field numbers, without the interface

```sh
protolens --db app.desc export message.binpb --field 3/1
```

### List the nodes another type fits better

```sh
protolens --db app.desc findings message.binpb
```

### Enable bash completion

```sh
source <(PROTOLENS_COMPLETE=bash protolens)
```

## See also

prototext(1), protoback(1), protoscan(1)
