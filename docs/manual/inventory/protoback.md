# `protoback`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `protoback`

Parse DESCRIPTOR_FILES and generate output based on the options given.

Help: `-h` 40 lines, `--help` 194 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `pb_files` | `position 1` |  | `DESCRIPTOR_FILES` |  |  |  | repeatable, several | Descriptor files and directories, relative to the -I roots. A first argument spelled `instantiate` is the subcommand: write `./instantiate` for a file of that name |
| `pb_path` | `-I`, `--import-root` |  | `PATH` |  |  |  | repeatable | Root for resolving relative DESCRIPTOR_FILES paths and for locating imports (repeatable; like protoc -I). A directory is read as-is; a file is read as a blob, standing for the descriptors embedded in it, one member per FileDescriptorProto found (what protoscan would have extracted). Defaults to the current directory. |
| `desc_root_old` | `--desc-root` |  | `PATH` |  |  |  | repeatable, hidden |  |
| `pb_path_deprecated` | `--pb-path` |  | `DIRECTORY` |  |  |  | repeatable, hidden | Deprecated alias for --desc-root. |
| `proto_out` | `-O`, `--out-dir` |  | `DIR` |  |  |  |  | Output directory for generated .proto files (created if absent). Not required when using --db-out, --schema-db-out, --scoring-html-out, or --dry-run. Defaults to the database's 'proto' directory when one of those is given; --no-proto-out suppresses that default. With --schema-db-out, DIR may not be inside its stub directory unless DIR is that stub's immediate 'proto' child. |
| `proto_out_old` | `--proto-out` |  | `DIR` |  |  |  | hidden |  |
| `no_proto_out` | `--no-proto-out` |  |  | `false` |  |  |  | Do not write .proto files. Suppresses the -O directory that --schema-db-out otherwise implies; an error if -O is also given. |
| `output_root_deprecated` | `--output-root` |  | `DIRECTORY` |  |  |  | hidden | Deprecated alias for --proto-out. |
| `emit_binary` | `-b`, `--emit-binary` |  |  | `false` |  |  |  | Also write binary descriptor files (.pb) alongside .proto output |
| `source_info` | `--source-info` |  |  | `false` |  |  |  | Embed a SourceCodeInfo synthesized from the reconstructed .proto text in binary descriptor output (-b, --schema-db-out). On by default. |
| `no_source_info` | `--no-source-info` |  |  | `false` |  |  |  | The negation of --source-info. |
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | Do not actually create .proto files |
| `proto_variant` | `--proto-variant` |  | `FILE` |  |  |  | hidden | Removed: refused, naming what replaces it |
| `use_variant` | `--use-variant` |  | `USE_VARIANT` |  | `any`, `empty`, `timestamp`, `duration`, `struct`, `wrappers`, `descriptor`, `source_context`, `field_mask`, `type`, `api`, `all` |  | repeatable, hidden |  |
| `builtin` | `--builtin` |  | `NAME` |  | `any`, `empty`, `timestamp`, `duration`, `struct`, `wrappers`, `descriptor`, `source_context`, `field_mask`, `type`, `api`, `all` |  | repeatable | Use the built-in copy of a well-known file, or of descriptor.proto, even when the input has one; `all` for every one. Repeatable. Without it, a built-in copy only fills in a file the input lacks. |
| `descriptor` | `--descriptor-proto` |  | `NAME` |  |  |  |  | The descriptor.proto the input was compiled against, by its name as imports write it. Without it, inferred from what the input's custom options extend: protoc's, unless they extend another package's. |
| `descriptor_old` | `--descriptor` |  | `NAME` |  |  |  | hidden |  |
| `profile` | `--profile` |  | `NAME` |  |  |  | repeatable | A saved set of options: looked up as a path (.yaml optional), then in $PROTOBACK_PROFILE_PATH's folders, then among the built-in profiles (prost). Repeatable, applied in order; options given on the command line override them. |
| `target` | `--target` |  | `TARGET` | `keep` | `keep`, `protoc`, `portable` |  |  | What reads the output: keep, the input's names and paths, nothing added (default); protoc, the vendor descriptor written as google/protobuf/descriptor.proto; portable, for a compiler that knows only its own descriptor. |
| `import_descriptor` | `--import-descriptor` |  |  | `false` |  |  |  | Under --target keep, import the descriptor in each file setting a built-in option only that descriptor declares (for a protoc that knows it only once loaded). |
| `editions` | `--editions` |  | `EDITIONS` | `keep` | `keep`, `proto2` |  |  | keep (default), or proto2: editions files written as proto2, as --force-proto2-for-editions does. |
| `export_used` | `--export-used` |  |  | `false` |  |  |  | Write export each message or enum its file leaves local and another written file uses, so that protoc compiles them: each commented, and reported (W31). |
| `repair_skew` | `--repair-skew` |  |  | `false` |  |  |  | Make the output compile despite version skew: add the import of the one written file defining a type used, comment out a field or method whose type no written file defines and an extension out of its extendee's ranges; each commented, and reported (W33 to W36). |
| `assume_feature` | `--assume-feature` |  | `[EDITION:]FEATURE=VALUE` |  |  |  | repeatable | Where a file written as editions lacks the source-only feature FEATURE (one a compiler strips from what it embeds), write it with VALUE, in every edition where it exists or in EDITION alone (2024, 2026), marked `// assumed` and reported (W38); a feature the descriptor holds is kept. Repeatable. Meant to make the output compile: the most permissive values (enforce_naming_style=STYLE_LEGACY, default_symbol_visibility=EXPORT_ALL) lift the checks. A file that lacked the feature may then compile back with an empty file-level `features` its input had not, and an assumed visibility can make it more permissive than its source; without the option, the output compiles back to the input. The assumption is visible in the output, and nowhere after it. |
| `no_builtin` | `--no-builtin` |  |  | `false` |  |  |  | Do not fill in, from built-in copies, the well-known files and the descriptor.proto the input lacks. |
| `keep_descriptor_path` | `--keep-descriptor-path` |  |  | `false` |  |  | hidden |  |
| `emit_descriptor` | `--emit-descriptor` |  |  | `false` |  |  |  | Write descriptor.proto to the output directory (default: on) |
| `no_emit_descriptor` | `--no-emit-descriptor` |  |  | `false` |  |  |  | The negation of --emit-descriptor. |
| `seeds` | `--include` |  | `PATTERN` |  |  |  | repeatable | FQDN or path pattern to treat as an output root. A name, with its kind as prefix: file:foo.proto (the file named foo.proto), desc:my.pkg.MyMsg (a message), enum:, serv: (a service), meth: (a method) or fdsc: (a field), the leading dot optional. Path (bare, or path: prefix): foo.pb (every FDP in that physical file), matched against the -I-relative path. Glob (either form): one *.proto (one level), vendor/** (recursive). |
| `seeds_old` | `-s`, `--seed` |  | `PATTERN` |  |  |  | repeatable, hidden |  |
| `stumps` | `--exclude` |  | `PATTERN` |  |  |  | repeatable | FQDN or path pattern to exclude from output. A name, with its kind as prefix: file:foo.proto (the file named foo.proto), desc:my.pkg.MyMsg (a message), enum:, serv: (a service), meth: (a method) or fdsc: (a field), the leading dot optional. Path (bare, or path: prefix): foo.pb (that physical file, never loaded), matched against the -I-relative path. Glob (either form): one *.proto (one level), vendor/** (recursive). |
| `stumps_old` | `-p`, `--prune` |  | `PATTERN` |  |  |  | repeatable, hidden |  |
| `filter_config` | `-f`, `--filter-config` |  | `FILE` |  |  |  |  | Path to a YAML file with "seed:"/"prune:" lists of FQDNs or path patterns (same syntax as --include and --exclude). Merged with any --include/--exclude given on the command line. |
| `filter_config_old` | `-C` |  | `FILE` |  |  |  | hidden |  |
| `moves` | `--move` |  | `OLD=TARGET[,TARGET...]` |  |  |  | repeatable | A file moved to one or several others: every import of OLD becomes imports of the TARGETs, and OLD is pruned. Repeatable; also a filter file's move: list (OLD: TARGET or OLD: [TARGET, ...]). |
| `report_out` | `--report-out` |  | `FILE` |  |  |  |  | Write a JSON report of the run to FILE: every warning, unsquashed and whatever -q shows, with its fields; every prune and move done; every directive that did not apply; the run itself. Written through a rename; a previous FILE is removed as the run starts, and a run that fails writes what it knows, "complete": false. |
| `force_proto2_output` | `--force-proto2-output` |  |  | `false` |  |  |  | Force all output to proto2 syntax, regardless of the input syntax. Without this flag, output syntax matches the input (polyglot mode). |
| `force_proto2_for_editions` | `--force-proto2-for-editions` |  |  | `false` |  |  |  | Translate editions-syntax files to proto2 in output and binary descriptors, the schema DB included. Symmetric with --force-proto2-output but limited to editions files only. Use this for readers that do not support editions, such as prost-reflect. |
| `prost_workaround` | `--prost-workaround` |  |  | `false` |  |  | hidden | Alias for --force-proto2-for-editions. |
| `redact_comments` | `--redact-comments` |  |  | `false` |  |  |  | Redact comments from reconstructed .proto files |
| `redact_orphans` | `--redact-orphans` |  |  | `false` |  |  |  | Redact orphans from reconstructed .proto files |
| `go_root` | `--go-root` |  | `TEXT` |  |  |  |  | Force go_package option in reconstructed .proto files |
| `db_out` | `--db-out` |  | `DIR` |  |  |  |  | Write the database inside DIR: DIR/db.desc (a FileDescriptorSet of all loaded files), DIR/hopcroft.rkyv (the scoring graph), DIR/index.rkyv (the lazy-loading index), and the .proto files under DIR/proto unless -O says otherwise. --db DIR reads it. |
| `build_schema_db` | `--schema-db-out` |  | `FILE` |  |  |  |  | Write the schema DB to FILE (must end in .desc). Writes FILE (FileDescriptorSet of all loaded FDPs), FILE-stem/hopcroft.rkyv (compiled scoring graph), and FILE-stem/index.rkyv (lazy-loading FDS index). If -O is also given, it may not be inside FILE-stem unless it is exactly FILE-stem/proto. |
| `build_schema_db_deprecated` | `--build-schema-db` |  | `FILE` |  |  |  | hidden | Deprecated alias for --schema-db-out. |
| `emit_scoring_yaml` | `--emit-scoring-yaml` |  |  | `false` |  |  |  | Write per-file scoring-graph YAML files alongside .proto output under --proto-out |
| `emit_extension_ranges` | `--emit-extension-ranges` |  |  | `false` |  |  |  | Record each message's extension ranges in the scoring graph, so that an unknown field number inside a declared range is not counted against the type |
| `emit_scoring_graphs` | `--emit-scoring-graphs` |  |  | `false` |  |  | hidden | Deprecated alias for --emit-scoring-yaml. |
| `emit_scoring_html` | `--scoring-html-out` |  | `FILE` |  |  |  |  | Write scoring-graph HTML visualisations to FILE; requires --schema-db-out |
| `emit_scoring_html_deprecated` | `--emit-scoring-html` |  | `FILE` |  |  |  | hidden | Deprecated alias for --scoring-html-out. |
| `emit_pyvis` | `--emit-pyvis` |  | `FILE` |  |  |  | hidden | Deprecated alias for --scoring-html-out. |
| `with_leaf_nodes` | `--with-leaf-nodes` |  |  | `false` |  |  |  | Include leaf (wire-type sink) nodes in --scoring-html-out graphs (hidden by default) |
| `pyvis_hide` | `--hide` |  | `TEXT` |  |  |  | repeatable | FQDN or glob pattern to hide from --scoring-html-out graphs (same syntax as --prune). Matched nodes and their incident edges are dropped from the HTML; no effect on the schema DB. |
| `debug` | `--debug` |  |  | `false` |  |  |  | Print detailed debug information (development only) |
| `fdp_plugin` | `--fdp-plugin` |  | `PATH` |  |  |  |  | Python file executed as a transformation hook on every FileDescriptorProto protoback reads, before anything reads it. Must define fdp_plugin(fdp), which mutates fdp in place. Called more than once per input file, so it must be deterministic; it must not read protoback's state. |
| `phase2_plugin_deprecated` | `--phase2-plugin` |  | `PATH` |  |  |  | hidden | Deprecated alias for --fdp-plugin; entry point phase2_plugin(ctx, fdp). |
| `fdp_plugin_cmd` | `--fdp-plugin-cmd` |  | `CMD` |  |  |  |  | A plugin in any language: the shell command line run once, spoken to in frames on its stdin and stdout. |
| `jobs` | `-j`, `--jobs` |  | `N` |  |  |  |  | The threads files render on; all cores by default. Any count writes the same bytes. |
| `keep_duplicates` | `--keep-duplicates` |  |  | `false` |  |  |  | Do not prune files whose symbols conflict with already-loaded files (legacy behaviour; by default conflicting files are silently pruned and a warning is emitted). |
| `detailed_warnings` | `--detailed-warnings` |  |  | `false` |  |  |  | Print every warning occurrence immediately as it is emitted (default: squash repeated warnings and show a count summary at the end). |
| `fail_on` | `--fail-on` |  | `CODE` |  |  |  | repeatable | Make the warnings of CODE (shown as "Warning [CODE]:") fail the run: it completes, then exits with status 3. Repeatable. |
| `quiet` | `-q`, `--quiet` |  |  | `false` |  |  |  | Say less on stderr: no progress, notes or warnings. Errors, the warnings --fail-on turns into the failure, and deprecation lines are always printed; --report-out keeps every warning. |
| `dump_resolved_features` | `--dump-resolved-features` |  | `TEXT` |  |  |  | hidden | (diagnostic) Dump resolved FeatureSet YAML for the named proto file and exit |
| `dump_graph` | `--dump-graph` |  | `TEXT` |  |  |  | hidden | (diagnostic) Write what phases 1 to 6 decided to the given file, and stop |
| `debug_fqdn` | `--debug-fqdn` |  |  | `false` |  |  |  | Print detailed information about FQDNs (development only) |

## `protoback instantiate`

Generate pseudo-random binary protobuf instances of message types

Help: `-h` 16 lines, `--help` 38 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `db` | `-d`, `--db` |  | `FILE` |  |  | `PROTOTOOLS_DB` |  | The database to draw from: a FileDescriptorSet, or a directory as `protoback --db-out` writes it. Else PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET |
| `descriptor_set_old` | `--descriptor-set` |  | `FILE` |  |  |  | hidden | Former spelling of --db |
| `descriptor_old` | `--descriptor` |  | `FILE` |  |  |  | hidden | Former spelling of --db |
| `output_root` | `-O`, `--out-dir` |  | `DIR` |  |  |  |  | Directory the instances are written under (default: the current directory) |
| `output_root_old` | `--output-root` |  | `DIR` |  |  |  | hidden | Former spelling of --out-dir |
| `rng_seed` | `--rng-seed` |  | `N` |  |  |  |  | The pseudo-random generator's seed |
| `seed_old` | `--seed` |  | `N` |  |  |  | hidden | Former spelling of --rng-seed |
| `max_depth` | `--max-depth` |  | `N` | `4` |  |  |  | Maximum recursion depth for nested messages |
| `max_repeated` | `--max-repeated` |  | `N` | `3` |  |  |  | Maximum number of elements for repeated fields |
| `quiet` | `-q`, `--quiet` |  |  | `false` |  |  |  | Say less on stderr: no progress, notes or warnings, and no paths on stdout. Errors and deprecation lines are always printed |
| `fqdns` | `position 1` |  | `TYPE` |  |  |  | required, repeatable, several | The message types to instantiate, fully qualified (leading dot optional) |

