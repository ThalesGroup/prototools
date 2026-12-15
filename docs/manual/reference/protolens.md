# `protolens`

Generated from the parser and the page's extras by its reference test (spec 0556 S7); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

```text
protolens [OPTIONS] [BLOB] [COMMAND]
```

Interactive TUI to decode, navigate, and extract raw bytes from a binary protobuf.

Enable shell completion: bash:  source <(PROTOLENS_COMPLETE=bash protolens) zsh:   source <(PROTOLENS_COMPLETE=zsh protolens) fish:  PROTOLENS_COMPLETE=fish protolens | source

## Options

- `-d, --db FILE`: The database, for root-type determination and type resolution: a FileDescriptorSet (raw binary or `#@ prototext`), or a directory as `protoback --db-out` writes it. Else PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET, as the other tools read it (environment `PROTOTOOLS_DB`)
- `-I, --import-root DIR`: Root directory `.proto` source files are resolved against for `v`'s jump-to-definition. When neither this nor its environment variable is set, the database's `proto/` directory, if it exists. Optional: `v` reports a message rather than failing at startup when no root is found (environment `PROTOTEXT_PROTO_ROOT`)
- `-t, --type NAME`: Root message type. If omitted, inferred automatically from --db (requires its scoring graph); if inference is unavailable or inconclusive, the blob is rendered with no known type
- `--raw`: Skip root-type inference and open the blob with no type at all, as raw wire bytes. Inference is the one startup phase whose cost scales with the size of the schema *database* rather than the blob, so on a large descriptor set this is the fast way in; it is also the way to look at a blob whose inferred type is wrong. A type can still be chosen interactively afterwards, via the override pane
- `--candidates GLOB`: Infer the root type only among types whose full name matches GLOB (`foo.bar.*`; `*` any run of characters, `?` one), repeatable. `findings` judges its nodes against them too. The heat cues keep every type
- `--candidate-files GLOB`: Likewise, types defined in a file matching GLOB (`foo/*.proto`), repeatable; with --candidates, a type matching either is one
- `--indent N`: Number of spaces per nesting level in the rendered text (default `2`)
- `--min-score N`: The lowest score an inferred root type may have and still be used : an integer, negative allowed, or `any` for no floor. Below it, the blob opens with no type, as on a tie; the override pane still lists every candidate. A score is matches minus weighted penalties, so a negative one means the type contradicts the bytes more than it explains them. Ignored with --type and --raw. Shares its env var with `prototext` (default `0`; environment `PROTOTEXT_MIN_SCORE`)
- `-j, --jobs N`: CPU budget for root-type inference. Inference is the one startup phase whose cost scales with the size of the schema database rather than the blob, and it divides cleanly: the candidate types are partitioned and swept in parallel.

  This is a ceiling for the whole session, not a target. It is clamped to the number of CPUs actually available to the process (which respects a cgroup quota and an affinity mask), and while the TUI is running one thread of it is left to the main loop. Defaults to every available CPU ("auto"); `1` restores the single-threaded sweep.
- `-q, --quiet`: Say less on stderr: no startup progress, notes or warnings. Errors and deprecation lines are always printed
- `--theme THEME`: Syntax-highlighting color palette. `system` probes the terminal's actual background once at startup and resolves to `dark` or `light` (default `system`; one of `dark`, `light`, `system`)
- `--override-preview-byte-budget BYTES`: Maximum number of interior bytes of a live-preview override candidate handed to the renderer — guards against a structurally mismatched candidate type making the recursive-descent decoder mis-parse arbitrary bytes into a pathologically large synthetic tree while the user is just browsing candidates. A truncated preview ends with a `...` line. A *confirmed* override is always rendered completely, regardless of this value (default `4096`)
- `--load-overrides FILE`: Previously-saved override collection (YAML, the same file `:save-overrides` writes) to apply when the TUI opens. A target-hash mismatch is a warning (to stderr), not a hard error. A missing file or malformed YAML is a hard error.

  Only applicable to the interactive TUI (no subcommand). For batch override loading, see `export --load-overrides`.
- `--assume-binary`: Take the blob for wire bytes without looking.

  A file whose first 13 bytes are `#@ prototext:` is normally decoded from the textual form instead. This says not to, for the rare binary blob that happens to begin with those bytes.
- `--eager-read`: Read the blob into memory instead of mapping it.

  A large binary blob is mapped, which keeps its pages evictable rather than making them the process's own. The cost is that the file must not change underneath the session: truncating it, or losing the network filesystem it lives on, turns a read into a `SIGBUS` rather than an error at startup. Use this for a blob that cannot be trusted to hold still.

  Mapping is declined by itself for a small blob and for anything that is not a regular file, so this is only needed for the case the size test cannot see.
- `--script FILE`: Guided walk through the blob to load. A missing or malformed file is a hard error.

  With no `--script`, the blob path with its extension replaced by `.script` is loaded if it exists.
- `--no-script`: Do not look for a script beside the blob
- `--no-packing-penalty`: Do not charge records whose packing contradicts the schema's declaration. By default such a record scores net zero, which is right when blobs and schemas come from the same build; turn it off for a corpus whose writers ignore the declaration
- `--script-height N`: Rows for the script pane, overriding its computed height: the script's tallest step, at most a third of the terminal
- `BLOB`: Binary protobuf to open in the interface, or a file's byte range, BLOB@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: BLOB@gzip@16!0..12 (zip, gzip, zstd, brotli, snappy, class, py). A subcommand takes its BLOB after its name

## `protolens export`

```text
protolens export [OPTIONS] <BLOB> [PATH]
```

Export one node's rendering (or, for the two descriptor formats, its synthetic schema) and exit, without entering the interactive TUI

### Options

- `BLOB`: The blob, as the interface takes it: a file, BLOB@START..END, an origin, or `-` for standard input
- `PATH`: Field path of the node to export, in positional-path notation (`/` = document root; `/1/2` = root's 1st child's 2nd child — same notation the TUI's status line displays per node)
- `--field PATH`: The node to export as a path of field numbers instead (`3[2]/1`; `3` is `3[0]`), as the server's decode and findings take it
- `--load-overrides FILE`: Previously-saved override collection (YAML, the same file `:save-overrides` writes) to apply before exporting. A target-hash mismatch is a warning (to stderr), not a hard error — same policy as `:restore-overrides`. A missing file or malformed YAML, unlike the TUI, is a hard error. Required when `--format` is `descriptor-binary`/`descriptor-prototext`
- `--format FORMAT`: Output format. Defaults to `prototext` (one of `binary`, `prototext`, `descriptor-binary`, `descriptor-prototext`, `payload`, `range`)
- `-o, --output FILE`: Write to FILE instead of stdout; `-` is stdout

## `protolens script`

```text
protolens script [OPTIONS] <BLOB>
```

Apply every step of the loaded script and write what each one produced, without entering the interactive TUI.

Which script is loaded is the root command's `--script` (or the one found beside the blob), so this subcommand has no script argument of its own.

### Options

- `BLOB`: The blob, as the interface takes it: a file, BLOB@START..END, an origin, or `-` for standard input
- `-o, --output FILE`: Write to FILE instead of stdout; `-` is stdout

## `protolens findings`

```text
protolens findings [OPTIONS] <BLOB>
```

The TUI's Findings view without a terminal: every node another type fits better (mismatch) or as well (tie), one JSON line each, then a summary line.

The nodes are the length-delimited fields and groups the heat cues mark, each scored against every type of the database. A finding names its node by field numbers (`3[2]/1`, the second occurrence of field 3, then its field 1) and, for a file, gives its bytes as BLOB@START..END, for prototext or protolens to read. The root type is --type, or the one inferred.

### Options

- `BLOB`: The blob, as the interface takes it: a file, BLOB@START..END, an origin, or `-` for standard input
- `--field PATH`: Sweep only this field and what is under it, a path of field numbers (`3[2]/1`; `3` is `3[0]`)
- `--max-nodes N`: Sweep at most N nodes, outermost first; the summary says how many were left
- `--min-len N`: Sweep only nodes of at least N bytes (their payload): how to spend --max-nodes on the large nodes
- `--max-len N`: Sweep only nodes of at most N bytes
- `--kind KIND`: List only this kind of finding, mismatch or tie. Every node is still scored: this shortens the answer, not the work (one of `mismatch`, `tie`)
- `--expand-unknown`: Sweep the nodes under a node with no type too: by default they are left out, and its finding counts them as `collapsed`
- `-o, --output FILE`: Write to FILE instead of stdout; `-` is stdout

## Exit status

- `0`: success, a closed standard output included.
- `1`: a failure: an input that can't be read, a path that doesn't resolve, no scoring graph where `findings` needs one.
- `2`: a usage error.

## Environment

- `PROTOTOOLS_DB`: the database when `--db` is not given; a catalog entry's name or a path. `PROTOTEXT_DESCRIPTOR_SET`, its former name, is read when it is unset.
- `PROTOTOOLS_CATALOG`: the catalog file whose names `--db` takes.
- `PROTOLENS_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print that shell's completion script and exit.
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
