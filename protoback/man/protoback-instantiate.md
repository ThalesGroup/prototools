# protoback instantiate: the man page's extras

## Environment

- `PROTOTOOLS_DB`: the database when `--db` is not given.
  `PROTOTEXT_DESCRIPTOR_SET`, its former name, is read when it is
  unset.

## Examples

### Two instances, reproducibly

```sh
protoback instantiate --db app.desc --rng-seed 42 -O out/ google.type.PostalAddress google.protobuf.Timestamp
```

## See also

protoback(1), prototext(1)
