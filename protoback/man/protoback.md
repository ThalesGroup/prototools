# protoback: the man page's extras

## Exit status

- `0`: success; also when an import is missing (warning W5).
- `1`: a failure; an input named on the command line and not found
  fails the run, the others still written.
- `2`: a usage error.
- `3`: a warning `--fail-on` names.

## Environment

- `PROTOBACK_PROFILE_PATH`: folders, separated by colons, where
  `--profile` looks for a profile after the current directory and
  before the built-in ones.
- `PROTOBACK_PYTHON`: the Python interpreter `--fdp-plugin` runs
  plugins with (default `python3`).
- `PROTOBACK_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print
  that shell's completion script and exit. DESCRIPTOR_FILES complete
  relative to the `-I` roots already on the command line, or to the
  members of an `-I` blob.
- `PROTOBACK_GEN_MAN`: a directory: write the man pages of `protoback`
  and `protoback instantiate` there and exit.

## Notes

Each `.pb` file holds one `FileDescriptorProto`: protoback reads no
`FileDescriptorSet` holding several (what `protoc --include_imports`
writes). Pass all the files together, and protoback resolves the
imports between them.

## Examples

### Rebuild the .proto files of descriptors found in a program

```sh
protoscan --out-dir found/ ./a.out
protoback -I found -O out/ --builtin descriptor
```

### Build a database for prototext and protolens

```sh
protoback -I found --db-out app.db
```

### One message and its dependencies only

```sh
protoback -I found -O out/ --include desc:.tutorial.Person
```

### Enable bash completion

```sh
source <(PROTOBACK_COMPLETE=bash protoback)
```

## See also

protoback-instantiate(1), protoscan(1), prototext(1), protoc(1)
