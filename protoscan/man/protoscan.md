# protoscan: the man page's extras

## Environment

- `PROTOSCAN_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print
  that shell's completion script and exit.
- `PROTOSCAN_GEN_MAN`: a directory: write this man page there and exit.

## Examples

### List the descriptors a program embeds, and where

```sh
protoscan --origin ./a.out
```

### Look inside its archives and compressed members too

```sh
protoscan --inflate --origin app.jar
```

### Write them out, with an index of where each came from

```sh
protoscan --out-dir extracted/ --origins-out extracted.tsv ./a.out
```

### Decode one found place as a descriptor

```sh
prototext decode --type google.protobuf.FileDescriptorProto ./a.out@4096..4352
```

### Enable bash completion

```sh
source <(PROTOSCAN_COMPLETE=bash protoscan)
```

## See also

prototext(1), protoback(1), git-seriate-fdp(1)
