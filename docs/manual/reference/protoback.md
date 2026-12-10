# `protoback`

Generated from the parser and the page's extras by its reference test (spec 0556 S7); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

```text
protoback [OPTIONS] [DESCRIPTOR_FILES]...
       protoback <COMMAND>
```

Parse DESCRIPTOR_FILES and generate output based on the options given.

## Options

- `DESCRIPTOR_FILES`: Descriptor files and directories, relative to the -I roots. A first argument spelled `instantiate` is the subcommand: write `./instantiate` for a file of that name
- `-I, --import-root PATH`: Root for resolving relative DESCRIPTOR_FILES paths and for locating imports (repeatable; like protoc -I). A directory is read as-is; a file is read as a blob, standing for the descriptors embedded in it, one member per FileDescriptorProto found (what protoscan would have extracted). Defaults to the current directory.
- `-O, --out-dir DIR`: Output directory for generated .proto files (created if absent). Not required when using --db-out, --schema-db-out, --scoring-html-out, or --dry-run. Defaults to the database's 'proto' directory when one of those is given; --no-proto-out suppresses that default. With --schema-db-out, DIR may not be inside its stub directory unless DIR is that stub's immediate 'proto' child.
- `--no-proto-out`: Do not write .proto files. Suppresses the -O directory that --schema-db-out otherwise implies; an error if -O is also given.
- `-b, --emit-binary`: Also write binary descriptor files (.pb) alongside .proto output
- `--source-info`: Embed a SourceCodeInfo synthesized from the reconstructed .proto text in binary descriptor output (-b, --schema-db-out). On by default.
- `--no-source-info`: The negation of --source-info.
- `--dry-run`: Do not actually create .proto files
- `--builtin NAME`: Use the built-in copy of a well-known file, or of descriptor.proto, even when the input has one; `all` for every one. Repeatable. Without it, a built-in copy only fills in a file the input lacks. (one of `any`, `empty`, `timestamp`, `duration`, `struct`, `wrappers`, `descriptor`, `source_context`, `field_mask`, `type`, `api`, `all`)
- `--descriptor-proto NAME`: The descriptor.proto the input was compiled against, by its name as imports write it. Without it, inferred from what the input's custom options extend: protoc's, unless they extend another package's.
- `--profile NAME`: A saved set of options: looked up as a path (.yaml optional), then in $PROTOBACK_PROFILE_PATH's folders, then among the built-in profiles (prost). Repeatable, applied in order; options given on the command line override them.
- `--target TARGET`: What reads the output: keep, the input's names and paths, nothing added (default); protoc, the vendor descriptor written as google/protobuf/descriptor.proto; portable, for a compiler that knows only its own descriptor. (default `keep`; one of `keep`, `protoc`, `portable`)
- `--import-descriptor`: Under --target keep, import the descriptor in each file setting a built-in option only that descriptor declares (for a protoc that knows it only once loaded).
- `--editions EDITIONS`: keep (default), or proto2: editions files written as proto2, as --force-proto2-for-editions does. (default `keep`; one of `keep`, `proto2`)
- `--export-used`: Write export each message or enum its file leaves local and another written file uses, so that protoc compiles them: each commented, and reported (W31).
- `--repair-skew`: Make the output compile despite version skew: add the import of the one written file defining a type used, comment out a field or method whose type no written file defines and an extension out of its extendee's ranges; each commented, and reported (W33 to W36).
- `--assume-feature [EDITION:]FEATURE=VALUE`: Where a file written as editions lacks the source-only feature FEATURE (one a compiler strips from what it embeds), write it with VALUE, in every edition where it exists or in EDITION alone (2024, 2026), marked `// assumed` and reported (W38); a feature the descriptor holds is kept. Repeatable. Meant to make the output compile: the most permissive values (enforce_naming_style=STYLE_LEGACY, default_symbol_visibility=EXPORT_ALL) lift the checks. A file that lacked the feature may then compile back with an empty file-level `features` its input had not, and an assumed visibility can make it more permissive than its source; without the option, the output compiles back to the input. The assumption is visible in the output, and nowhere after it.
- `--no-builtin`: Do not fill in, from built-in copies, the well-known files and the descriptor.proto the input lacks.
- `--emit-descriptor`: Write descriptor.proto to the output directory (default: on)
- `--no-emit-descriptor`: The negation of --emit-descriptor.
- `--include PATTERN`: FQDN or path pattern to treat as an output root. A name, with its kind as prefix: file:foo.proto (the file named foo.proto), desc:my.pkg.MyMsg (a message), enum:, serv: (a service), meth: (a method) or fdsc: (a field), the leading dot optional. Path (bare, or path: prefix): foo.pb (every FDP in that physical file), matched against the -I-relative path. Glob (either form): one *.proto (one level), vendor/** (recursive).
- `--exclude PATTERN`: FQDN or path pattern to exclude from output. A name, with its kind as prefix: file:foo.proto (the file named foo.proto), desc:my.pkg.MyMsg (a message), enum:, serv: (a service), meth: (a method) or fdsc: (a field), the leading dot optional. Path (bare, or path: prefix): foo.pb (that physical file, never loaded), matched against the -I-relative path. Glob (either form): one *.proto (one level), vendor/** (recursive).
- `-f, --filter-config FILE`: Path to a YAML file with "seed:"/"prune:" lists of FQDNs or path patterns (same syntax as --include and --exclude). Merged with any --include/--exclude given on the command line.
- `--move OLD=TARGET[,TARGET...]`: A file moved to one or several others: every import of OLD becomes imports of the TARGETs, and OLD is pruned. Repeatable; also a filter file's move: list (OLD: TARGET or OLD: [TARGET, ...]).
- `--report-out FILE`: Write a JSON report of the run to FILE: every warning, unsquashed and whatever -q shows, with its fields; every prune and move done; every directive that did not apply; the run itself. Written through a rename; a previous FILE is removed as the run starts, and a run that fails writes what it knows, "complete": false.
- `--force-proto2-output`: Force all output to proto2 syntax, regardless of the input syntax. Without this flag, output syntax matches the input (polyglot mode).
- `--force-proto2-for-editions`: Translate editions-syntax files to proto2 in output and binary descriptors, the schema DB included. Symmetric with --force-proto2-output but limited to editions files only. Use this for readers that do not support editions, such as prost-reflect.
- `--redact-comments`: Redact comments from reconstructed .proto files
- `--redact-orphans`: Redact orphans from reconstructed .proto files
- `--go-root TEXT`: Force go_package option in reconstructed .proto files
- `--db-out DIR`: Write the database inside DIR: DIR/db.desc (a FileDescriptorSet of all loaded files), DIR/hopcroft.rkyv (the scoring graph), DIR/index.rkyv (the lazy-loading index), and the .proto files under DIR/proto unless -O says otherwise. --db DIR reads it.
- `--schema-db-out FILE`: Write the schema DB to FILE (must end in .desc). Writes FILE (FileDescriptorSet of all loaded FDPs), FILE-stem/hopcroft.rkyv (compiled scoring graph), and FILE-stem/index.rkyv (lazy-loading FDS index). If -O is also given, it may not be inside FILE-stem unless it is exactly FILE-stem/proto.
- `--emit-scoring-yaml`: Write per-file scoring-graph YAML files alongside .proto output under --proto-out
- `--emit-extension-ranges`: Record each message's extension ranges in the scoring graph, so that an unknown field number inside a declared range is not counted against the type
- `--scoring-html-out FILE`: Write scoring-graph HTML visualisations to FILE; requires --schema-db-out
- `--with-leaf-nodes`: Include leaf (wire-type sink) nodes in --scoring-html-out graphs (hidden by default)
- `--hide TEXT`: FQDN or glob pattern to hide from --scoring-html-out graphs (same syntax as --prune). Matched nodes and their incident edges are dropped from the HTML; no effect on the schema DB.
- `--debug`: Print detailed debug information (development only)
- `--fdp-plugin PATH`: Python file executed as a transformation hook on every FileDescriptorProto protoback reads, before anything reads it. Must define fdp_plugin(fdp), which mutates fdp in place. Called more than once per input file, so it must be deterministic; it must not read protoback's state.
- `--fdp-plugin-cmd CMD`: A plugin in any language: the shell command line run once, spoken to in frames on its stdin and stdout.
- `-j, --jobs N`: The threads files render on; all cores by default. Any count writes the same bytes.
- `--keep-duplicates`: Do not prune files whose symbols conflict with already-loaded files (legacy behaviour; by default conflicting files are silently pruned and a warning is emitted).
- `--detailed-warnings`: Print every warning occurrence immediately as it is emitted (default: squash repeated warnings and show a count summary at the end).
- `--fail-on CODE`: Make the warnings of CODE (shown as "Warning [CODE]:") fail the run: it completes, then exits with status 3. Repeatable.
- `-q, --quiet`: Say less on stderr: no progress, notes or warnings. Errors, the warnings --fail-on turns into the failure, and deprecation lines are always printed; --report-out keeps every warning.
- `--debug-fqdn`: Print detailed information about FQDNs (development only)

## `protoback instantiate`

```text
protoback instantiate [OPTIONS] <TYPE>...
```

Generate pseudo-random binary protobuf instances of message types

### Options

- `-d, --db FILE`: The database to draw from: a FileDescriptorSet, or a directory as `protoback --db-out` writes it. Else PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET (environment `PROTOTOOLS_DB`)
- `-O, --out-dir DIR`: Directory the instances are written under (default: the current directory)
- `--rng-seed N`: The pseudo-random generator's seed
- `--max-depth N`: Maximum recursion depth for nested messages (default `4`)
- `--max-repeated N`: Maximum number of elements for repeated fields (default `3`)
- `-q, --quiet`: Say less on stderr: no progress, notes or warnings, and no paths on stdout. Errors and deprecation lines are always printed
- `TYPE`: The message types to instantiate, fully qualified (leading dot optional)

## Warnings

Each warning line reads `Warning [CODE]: message`; `--fail-on CODE` makes a code fail the run (exit status 3).

- `W1`: a file not found on the -I path; skipped (summarized with W5)
- `W2`: an editions file written as proto2 (--force-proto2-for-editions)
- `W3`: a duplicate pruned: a symbol, or an extension number on one extendee
- `W4`: an unresolvable type
- `W5`: a missing dependency
- `W6`: an option value or a file that cannot be rendered
- `W7`: a file shadowed by one of the same name under another -I root
- `W8`: a descriptor the pool refuses while loading
- `W9`: an unparseable file skipped while loading
- `W10`: a circular dependency
- `W11`: a prune pattern matching nothing
- `W12`: a seed pattern matching nothing
- `W13`: two files rewritten onto one path, the variant's descriptor.proto kept
- `W14`: --dump-resolved-features: a file not loaded
- `W15`: an input that cannot be parsed
- `W16`: a self-dependency stripped
- `W17`: a variant key no tool reads
- `W18`: a deprecated option or variable
- `W19`: a file the descriptor pool refuses: its options not rendered
- `W20`: a schema-database entry that cannot be built
- `W21`: a scoring-graph entry that cannot be built
- `W22`: an option field the options type does not declare: an orphan
- `W23`: an import of a pruned file stripped from its importer
- `W24`: a definition lost to a move: no file its importer sees defines it
- `W25`: a move that is idle: nothing imports its file, no input holds it
- `W26`: a move that is wrong, not applied (or a target the input lacks)
- `W27`: the input's own google/protobuf/descriptor.proto dropped for the vendor descriptor
- `W28`: an option the target's reader cannot represent, redacted
- `W29`: a profile folder's file replacing an input's copy that defines something it lacks
- `W30`: an edition 2024 file written with enforce_naming_style = STYLE_LEGACY (target portable)
- `W31`: a symbol local to its file written export: another file uses it (--export-used)
- `W32`: a nested symbol another file uses, which STRICT visibility can't export (--export-used)
- `W33`: an import added: the one written file defining a type used (--repair-skew)
- `W34`: a field or method commented out: its type is defined in no file (--repair-skew)
- `W35`: an extension commented out: its number is in no extension range of its extendee (--repair-skew)
- `W36`: a type several written files define, not imported: not repaired (--repair-skew)
- `W37`: the Python protobuf imported is older than reproto's descriptor.proto
- `W38`: a source-only feature the descriptor lacks, written as --assume-feature declares (spec 0523)
- `T1`: text: a field by number declared nowhere, read as length-delimited
- `T2`: text: a string protoc printed as a message, rebuilt
- `T3`: text: an [extension] declared nowhere, skipped
- `T4`: text: a field name declared nowhere, skipped
- `A1` to `D2`: the anomalies a reconstructed *.proto* records in its comments

## Exit status

- `0`: success; also when an import is missing (warning W5).
- `1`: a failure; an input named on the command line and not found fails the run, the others still written.
- `2`: a usage error.
- `3`: a warning `--fail-on` names.

## Environment

- `PROTOBACK_PROFILE_PATH`: folders, separated by colons, where `--profile` looks for a profile after the current directory and before the built-in ones.
- `PROTOBACK_PYTHON`: the Python interpreter `--fdp-plugin` runs plugins with (default `python3`).
- `PROTOBACK_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print that shell's completion script and exit. DESCRIPTOR_FILES complete relative to the `-I` roots already on the command line, or to the members of an `-I` blob.
- `PROTOBACK_GEN_MAN`: a directory: write the man pages of `protoback` and `protoback instantiate` there and exit.

## Notes

Each `.pb` file holds one `FileDescriptorProto`: protoback reads no `FileDescriptorSet` holding several (what `protoc --include_imports` writes). Pass all the files together, and protoback resolves the imports between them.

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
