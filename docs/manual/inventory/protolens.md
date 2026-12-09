# `protolens`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `protolens`

Terminal viewer to decode, navigate and extract binary protobuf messages

Help: `-h` 55 lines, `--help` 105 lines; spec numbers in `--help`: 21.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `descriptor_set` | `--descriptor-set` |  | `DESCRIPTOR_SET` |  |  | `PROTOTEXT_DESCRIPTOR_SET` | global | FileDescriptorSet for root-type determination and type resolution. May be a raw binary FileDescriptorSet or a `#@ prototext`-format FileDescriptorSet. Shares its env var with `prototext`/`reproto` (spec 0090), so a single `PROTOTEXT_DESCRIPTOR_SET` covers the whole toolset |
| `proto_root` | `-I`, `--proto-root` |  | `PROTO_ROOT` |  |  | `PROTOTEXT_PROTO_ROOT` | global | Root directory `.proto` source files are resolved against for `v`'s jump-to-definition (spec 0144). Shares its env var naming with `PROTOTEXT_DESCRIPTOR_SET` (spec 0090); set externally by the internal `prototools` package embedding this repo. When neither this nor the env var is set, falls back to `<stub>/proto/` next to `--descriptor-set` (`<stub>` = descriptor-set path with its extension stripped — the same stub `reproto --schema-db-out` uses), if that directory exists (spec 0155 G2). Still fully optional — `v` reports a message rather than failing at startup when no root is found either way |
| `type` | `-t`, `--type` |  | `TYPE` |  |  |  | global | Root message type. If omitted, inferred automatically from --descriptor-set (requires a hopcroft.rkyv scoring graph next to it); if inference is unavailable or inconclusive, the blob is rendered with no known type |
| `raw` | `--raw` |  |  | `false` |  |  | global | Skip root-type inference and open the blob with no type at all, as raw wire bytes (spec 0168). Inference is the one startup phase whose cost scales with the size of the schema *database* rather than the blob, so on a large descriptor set this is the fast way in; it is also the way to look at a blob whose inferred type is wrong. A type can still be chosen interactively afterwards, via the override pane |
| `candidates` | `--candidates` |  | `GLOB` |  |  |  | repeatable, global | Infer the root type only among types whose full name matches GLOB (`foo.bar.*`; `*` any run of characters, `?` one), repeatable (spec 0548). `findings` judges its nodes against them too. The heat cues keep every type |
| `candidate_files` | `--candidate-files` |  | `GLOB` |  |  |  | repeatable, global | Likewise, types defined in a file matching GLOB (`foo/*.proto`), repeatable; with --candidates, a type matching either is one |
| `indent` | `--indent` |  | `INDENT` | `2` |  |  | global | Number of spaces per nesting level in the rendered text |
| `min_score` | `--min-score` |  | `N` | `0` |  | `PROTOTEXT_MIN_SCORE` | global | The lowest score an inferred root type may have and still be used (spec 0389): an integer, negative allowed, or `any` for no floor. Below it, the blob opens with no type, as on a tie; the override pane still lists every candidate. A score is matches minus weighted penalties, so a negative one means the type contradicts the bytes more than it explains them. Ignored with --type and --raw. Shares its env var with `prototext` |
| `jobs` | `-j`, `--jobs` |  | `JOBS` | `12` |  |  | global | CPU budget for root-type inference (spec 0217). Inference is the one startup phase whose cost scales with the size of the schema database rather than the blob, and it divides cleanly: the candidate types are partitioned and swept in parallel |
| `theme` | `--theme` |  | `THEME` | `system` | `dark`, `light`, `system` |  | global | Syntax-highlighting color palette (spec 0116 §9). `system` probes the terminal's actual background once at startup and resolves to `dark` or `light` |
| `override_preview_byte_budget` | `--override-preview-byte-budget` |  | `OVERRIDE_PREVIEW_BYTE_BUDGET` | `4096` |  |  | global | Maximum number of interior bytes of a live-preview override candidate handed to the renderer (spec 0174) — guards against a structurally mismatched candidate type making the recursive-descent decoder mis-parse arbitrary bytes into a pathologically large synthetic tree while the user is just browsing candidates. A truncated preview ends with a `...` line. A *confirmed* override is always rendered completely, regardless of this value |
| `load_overrides` | `--load-overrides` |  | `LOAD_OVERRIDES` |  |  |  |  | Previously-saved override collection (spec 0117 §4 YAML, the same file `:save-overrides` writes) to apply when the TUI opens. A target-hash mismatch is a warning (to stderr), not a hard error (spec 0354 S3). A missing file or malformed YAML is a hard error |
| `assume_binary` | `--assume-binary` |  |  | `false` |  |  | global | Take the blob for wire bytes without looking (spec 0216 S29) |
| `eager_read` | `--eager-read` |  |  | `false` |  |  | global | Read the blob into memory instead of mapping it (spec 0216 S29) |
| `script` | `--script` |  | `SCRIPT` |  |  |  | global | Guided walk through the blob to load (spec 0271). A missing or malformed file is a hard error |
| `no_script` | `--no-script` |  |  | `false` |  |  | global | Do not look for a script beside the blob (spec 0271 S1) |
| `no_packing_penalty` | `--no-packing-penalty` |  |  | `false` |  |  | global | Do not charge records whose packing contradicts the schema's declaration (spec 0371). By default such a record scores net zero, which is right when blobs and schemas come from the same build; turn it off for a corpus whose writers ignore the declaration |
| `script_height` | `--script-height` |  | `SCRIPT_HEIGHT` |  |  |  | global | Rows for the script pane, overriding its computed height: the script's tallest step, at most a third of the terminal (spec 0400 S1) |
| `blob` | `position 1` |  | `BLOB` |  |  |  | required | Binary protobuf to decode, or a file's byte range, BLOB@START..END (END exclusive; decimal, or hexadecimal with 0x), or any origin protoscan --origin prints, inside a member: BLOB@gzip@16!0..12 (zip, gzip, zstd, brotli, snappy, class) |

## `protolens export`

Export one node's rendering (or, for the two descriptor formats, its synthetic schema) and exit, without entering the interactive TUI

Help: `-h` 52 lines, `--help` 108 lines; spec numbers in `--help`: 21.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `path` | `position 1` |  | `PATH` |  |  |  |  | Field path of the node to export, in positional-path notation (`/` = document root; `/1/2` = root's 1st child's 2nd child — same notation the TUI's status line displays per node) |
| `field` | `--field` |  | `FIELD` |  |  |  |  | The node to export as a path of field numbers instead (`3[2]/1`; `3` is `3[0]`), as the server's decode and findings take it |
| `load_overrides` | `--load-overrides` |  | `LOAD_OVERRIDES` |  |  |  |  | Previously-saved override collection (spec 0117 §4 YAML, the same file `:save-overrides` writes) to apply before exporting. A target-hash mismatch is a warning (to stderr), not a hard error — same policy as `:restore-overrides` (spec 0354 S3). A missing file or malformed YAML, unlike the TUI, is a hard error. Required when `--format` is `descriptor-binary`/`descriptor-prototext` (spec 0156 G9) |
| `format` | `--format` |  | `FORMAT` |  | `binary`, `prototext`, `descriptor-binary`, `descriptor-prototext`, `payload`, `range` |  |  | Output format. Defaults to `prototext` |
| `output` | `-o`, `--output` |  | `OUTPUT` |  |  |  |  | Write to this file instead of stdout |

## `protolens quit`

Run every startup phase and exit, without entering the interactive TUI (spec 0198) — the startup-time benchmark target

Help: `-h` 41 lines, `--help` 88 lines; spec numbers in `--help`: 18.

## `protolens script`

Apply every step of the loaded script and write what each one produced, without entering the interactive TUI (spec 0271 S14)

Help: `-h` 43 lines, `--help` 89 lines; spec numbers in `--help`: 17.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `output` | `-o`, `--output` |  | `OUTPUT` |  |  |  |  | Write to this file instead of stdout |

## `protolens findings`

The TUI's Findings view without a terminal (spec 0543 S16): every node another type fits better (mismatch) or as well (tie), one JSON line each, then a summary line

Help: `-h` 55 lines, `--help` 109 lines; spec numbers in `--help`: 17.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `field` | `--field` |  | `PATH` |  |  |  |  | Sweep only this field and what is under it, a path of field numbers (`3[2]/1`; `3` is `3[0]`) |
| `max_nodes` | `--max-nodes` |  | `N` |  |  |  |  | Sweep at most N nodes, outermost first; the summary says how many were left |
| `min_len` | `--min-len` |  | `N` |  |  |  |  | Sweep only nodes of at least N bytes (their payload): how to spend --max-nodes on the large nodes |
| `max_len` | `--max-len` |  | `N` |  |  |  |  | Sweep only nodes of at most N bytes |
| `kind` | `--kind` |  | `KIND` |  | `mismatch`, `tie` |  |  | List only this kind of finding, mismatch or tie. Every node is still scored: this shortens the answer, not the work |
| `expand_unknown` | `--expand-unknown` |  |  | `false` |  |  |  | Sweep the nodes under a node with no type too: by default they are left out, and its finding counts them as `collapsed` |
| `output` | `-o`, `--output` |  | `OUTPUT` |  |  |  |  | Write to this file instead of stdout |

