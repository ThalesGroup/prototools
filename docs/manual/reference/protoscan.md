# `protoscan`

Generated from the parser and the page's extras by its reference test (spec 0556 S7); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

```text
protoscan [OPTIONS] <FILE>
```

Find the protobuf descriptors embedded in a binary.

Prints the file name of each FileDescriptorProto found in FILE, in order. With --out-dir, also writes each one to DIR/<name>, its .proto suffix replaced by .pb, creating directories as needed, and an index of where each came from (--origins-out). With --inflate, also looks into zip, gzip and zstd members, Java class files and Python modules, nested up to 3 deep.

Exit status: 0 when the scan ran, whatever it found; 1 when FILE can't be read, a descriptor can't be written, or one would overwrite the index; 2 for a usage error.

On stderr, two line forms are stable until 1.0, for scripts: `skipped PLACE: REASON`, one per member not read, and `protoscan: members read: ...`, with --inflate. Any other line may change.

## Options

- `FILE`: The binary to scan; `-` reads standard input
- `-O, --out-dir DIR`: Write each descriptor found under DIR, as <name>.pb, and the index (--origins-out)
- `--origins-out FILE`: With --out-dir, write the index to FILE (by default DIR/origins.tsv): one line per descriptor found, in scan order, with no header, its name, its origin and the file it is in under DIR, tab-separated; a tab, a newline or a backslash in a name or an origin written `\t`, `\n`, `\\`. Given, it also stops the listing on stdout, which --out-dir drops at 1.0
- `--inflate`: Look into zip, gzip and zstd members, Java class files and Python modules (`*.py` in an archive, read for their literals) too, nested up to 3 deep.

  Members skipped (encrypted, another compression method, a limit reached) are reported on standard error.
- `--max-member MIB`: With --inflate, the most one member may inflate to, in MiB: a larger one is skipped (`member-limit`). Memory follows it (default `256`)
- `--max-total MIB`: With --inflate, the most the input may inflate to in all, in MiB: past it, members are skipped (`input-limit`). Time follows it (default `1024`)
- `--origin`: Print where each descriptor was found: NAME, a tab, its origin.

  The origin is its byte range, `START..END`, preceded with --inflate by the members it was found in, such as `gzip@2203648!0..1536` or `zip@7340032!assets/api.binpb!88..4210`.
- `-q, --quiet`: Say less on stderr: no members skipped, no members line. Errors and deprecation lines are always printed

## Environment

- `PROTOSCAN_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print that shell's completion script and exit.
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
