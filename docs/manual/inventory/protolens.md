# `protolens`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `protolens`

Terminal viewer to decode, navigate and extract binary protobuf messages

Help: `-h` 22 lines, `--help` 105 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `descriptor_set` | `-d`, `--db` |  | `FILE` |  |  | `PROTOTOOLS_DB` | global | The database, for root-type determination and type resolution: a FileDescriptorSet (raw binary or `#@ prototext`), or a directory as `protoback --db-out` writes it. Else PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET, as the other tools read it |
| `descriptor_set_old` | `--descriptor-set` |  | `FILE` |  |  |  | global, hidden | Former spelling of --db |
| `proto_root` | `-I`, `--import-root` |  | `DIR` |  |  | `PROTOTEXT_PROTO_ROOT` | global | Root directory `.proto` source files are resolved against for `v`'s jump-to-definition. When neither this nor its environment variable is set, the database's `proto/` directory, if it exists. Optional: `v` reports a message rather than failing at startup when no root is found |
| `proto_root_old` | `--proto-root` |  | `DIR` |  |  |  | global, hidden | Former spelling of --import-root |
| `type` | `-t`, `--type` |  | `NAME` |  |  |  | global | Root message type. If omitted, inferred automatically from --db (requires its scoring graph); if inference is unavailable or inconclusive, the blob is rendered with no known type |
| `raw` | `--raw` |  |  | `false` |  |  | global | Skip root-type inference and open the blob with no type at all, as raw wire bytes. Inference is the one startup phase whose cost scales with the size of the schema *database* rather than the blob, so on a large descriptor set this is the fast way in; it is also the way to look at a blob whose inferred type is wrong. A type can still be chosen interactively afterwards, via the override pane |
| `candidates` | `--candidates` |  | `GLOB` |  |  |  | repeatable, global | Infer the root type only among types whose full name matches GLOB (`foo.bar.*`; `*` any run of characters, `?` one), repeatable. `findings` judges its nodes against them too. The heat cues keep every type |
| `candidate_files` | `--candidate-files` |  | `GLOB` |  |  |  | repeatable, global | Likewise, types defined in a file matching GLOB (`foo/*.proto`), repeatable; with --candidates, a type matching either is one |
| `indent` | `--indent` |  | `N` | `2` |  |  | global | Number of spaces per nesting level in the rendered text |
| `min_score` | `--min-score` |  | `N` | `0` |  | `PROTOTEXT_MIN_SCORE` | global | The lowest score an inferred root type may have and still be used : an integer, negative allowed, or `any` for no floor. Below it, the blob opens with no type, as on a tie; the override pane still lists every candidate. A score is matches minus weighted penalties, so a negative one means the type contradicts the bytes more than it explains them. Ignored with --type and --raw. Shares its env var with `prototext` |
| `jobs` | `-j`, `--jobs` |  | `N` |  |  |  | global | CPU budget for root-type inference. Inference is the one startup phase whose cost scales with the size of the schema database rather than the blob, and it divides cleanly: the candidate types are partitioned and swept in parallel |
| `quiet` | `-q`, `--quiet` |  |  | `false` |  |  | global | Say less on stderr: no startup progress, notes or warnings. Errors and deprecation lines are always printed |
| `theme` | `--theme` |  | `THEME` | `system` | `dark`, `light`, `system` |  | global | Syntax-highlighting color palette. `system` probes the terminal's actual background once at startup and resolves to `dark` or `light` |
| `override_preview_byte_budget` | `--override-preview-byte-budget` |  | `BYTES` | `4096` |  |  | global | Maximum number of interior bytes of a live-preview override candidate handed to the renderer — guards against a structurally mismatched candidate type making the recursive-descent decoder mis-parse arbitrary bytes into a pathologically large synthetic tree while the user is just browsing candidates. A truncated preview ends with a `...` line. A *confirmed* override is always rendered completely, regardless of this value |
| `load_overrides` | `--load-overrides` |  | `FILE` |  |  |  |  | Previously-saved override collection (YAML, the same file `:save-overrides` writes) to apply when the TUI opens. A target-hash mismatch is a warning (to stderr), not a hard error. A missing file or malformed YAML is a hard error |
| `assume_binary` | `--assume-binary` |  |  | `false` |  |  | global | Take the blob for wire bytes without looking |
| `eager_read` | `--eager-read` |  |  | `false` |  |  | global | Read the blob into memory instead of mapping it |
| `script` | `--script` |  | `FILE` |  |  |  | global | Guided walk through the blob to load. A missing or malformed file is a hard error |
| `no_script` | `--no-script` |  |  | `false` |  |  | global | Do not look for a script beside the blob |
| `no_packing_penalty` | `--no-packing-penalty` |  |  | `false` |  |  | global | Do not charge records whose packing contradicts the schema's declaration. By default such a record scores net zero, which is right when blobs and schemas come from the same build; turn it off for a corpus whose writers ignore the declaration |
| `script_height` | `--script-height` |  | `N` |  |  |  | global | Rows for the script pane, overriding its computed height: the script's tallest step, at most a third of the terminal |
| `blob_arg` | `position 1` |  | `BLOB` |  |  |  |  | Binary protobuf to open in the interface, or a file's byte range, BLOB@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: BLOB@gzip@16!0..12 (zip, gzip, zstd, brotli, snappy, class, py). A subcommand takes its BLOB after its name |

## `protolens export`

Export one node's rendering (or, for the two descriptor formats, its synthetic schema) and exit, without entering the interactive TUI

Help: `-h` 19 lines, `--help` 112 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `blob` | `position 1` |  | `BLOB` |  |  |  | required | The blob, as the interface takes it: a file, BLOB@START..END, an origin, or `-` for standard input |
| `path` | `position 2` |  | `PATH` |  |  |  |  | Field path of the node to export, in positional-path notation (`/` = document root; `/1/2` = root's 1st child's 2nd child — same notation the TUI's status line displays per node) |
| `field` | `--field` |  | `PATH` |  |  |  |  | The node to export as a path of field numbers instead (`3[2]/1`; `3` is `3[0]`), as the server's decode and findings take it |
| `load_overrides` | `--load-overrides` |  | `FILE` |  |  |  |  | Previously-saved override collection (YAML, the same file `:save-overrides` writes) to apply before exporting. A target-hash mismatch is a warning (to stderr), not a hard error — same policy as `:restore-overrides`. A missing file or malformed YAML, unlike the TUI, is a hard error. Required when `--format` is `descriptor-binary`/`descriptor-prototext` |
| `format` | `--format` |  | `FORMAT` |  | `binary`, `prototext`, `descriptor-binary`, `descriptor-prototext`, `payload`, `range` |  |  | Output format. Defaults to `prototext` |
| `output` | `-o`, `--output` |  | `FILE` |  |  |  |  | Write to FILE instead of stdout; `-` is stdout |

## `protolens quit`

Hidden.

Run every startup phase and exit, without entering the interactive TUI — the startup-time benchmark target

Help: `-h` 14 lines, `--help` 93 lines; spec numbers in `--help`: 1.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `blob` | `position 1` |  | `BLOB` |  |  |  | required | The blob, as the interface takes it: a file, BLOB@START..END, an origin, or `-` for standard input |

## `protolens script`

Apply every step of the loaded script and write what each one produced, without entering the interactive TUI

Help: `-h` 15 lines, `--help` 94 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `blob` | `position 1` |  | `BLOB` |  |  |  | required | The blob, as the interface takes it: a file, BLOB@START..END, an origin, or `-` for standard input |
| `output` | `-o`, `--output` |  | `FILE` |  |  |  |  | Write to FILE instead of stdout; `-` is stdout |

## `protolens findings`

The TUI's Findings view without a terminal: every node another type fits better (mismatch) or as well (tie), one JSON line each, then a summary line

Help: `-h` 21 lines, `--help` 114 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `blob` | `position 1` |  | `BLOB` |  |  |  | required | The blob, as the interface takes it: a file, BLOB@START..END, an origin, or `-` for standard input |
| `field` | `--field` |  | `PATH` |  |  |  |  | Sweep only this field and what is under it, a path of field numbers (`3[2]/1`; `3` is `3[0]`) |
| `max_nodes` | `--max-nodes` |  | `N` |  |  |  |  | Sweep at most N nodes, outermost first; the summary says how many were left |
| `min_len` | `--min-len` |  | `N` |  |  |  |  | Sweep only nodes of at least N bytes (their payload): how to spend --max-nodes on the large nodes |
| `max_len` | `--max-len` |  | `N` |  |  |  |  | Sweep only nodes of at most N bytes |
| `kind` | `--kind` |  | `KIND` |  | `mismatch`, `tie` |  |  | List only this kind of finding, mismatch or tie. Every node is still scored: this shortens the answer, not the work |
| `expand_unknown` | `--expand-unknown` |  |  | `false` |  |  |  | Sweep the nodes under a node with no type too: by default they are left out, and its finding counts them as `collapsed` |
| `output` | `-o`, `--output` |  | `FILE` |  |  |  |  | Write to FILE instead of stdout; `-` is stdout |

