# `prototools-mcp`: the server's tools

Generated from `tools/list` by the server's inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it. The server's own options are in `prototools-mcp.md`.

## `about`

Say what the server sees: its roots, the catalog of databases with each entry's status, the database calls without `db` use and where that choice came from, the databases loaded, and the server's version. It loads nothing.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|

## `address_range`

Map ELF virtual addresses (`vaddr` and `len`, or many as `ranges`) to the file bytes holding them, as FILE@START..END for guess_type, decode and findings. These are the bytes on disk, not as loaded, relocated or patched: pass those as hex instead. On disk, a pointer relocated with RELR holds its link-time address and converts as it is; a RELA slot is zero, its address being the relocation's addend.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `path` | string | yes |  |  | An ELF executable or library under the server's roots; a relative path is relative to the server's first root. |
| `vaddr` | `Number` or null |  |  |  | The virtual address: a number, or a string in decimal or 0x hex. With `len`; or give `ranges` instead. |
| `len` | `Number` or null |  |  |  | How many bytes: a number, or a string in decimal or 0x hex. |
| `ranges` | array of `Address` or null |  |  |  | Many addresses at once (at most 4096), instead of `vaddr` and `len`: one result per entry, in order, a failing entry reported in its place. |

- `Number`: integer or string. An integer given as a number or as a string, decimal or `0x` hexadecimal.
- `Address`: `vaddr` (`Number`), `len` (`Number`). One address of `ranges`.

## `decode`

Decode a protobuf blob as a type (guessed when not given), as a flat list of fields in document order, each with its path of field numbers, name, type, byte offsets and value. A bytes value gives its first bytes in hex and, for a file, its place as FILE@START..END for another call. Large messages continue with `cursor`; `field` decodes one field only.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `blob` | `BlobArg` | yes |  |  | The bytes: a file under the roots, a range or member of one, or the bytes themselves. |
| `type` | string or null |  |  |  | The message type, fully qualified; guessed when absent. |
| `candidates` | array of string or null |  |  |  | Rank only types whose full name matches one of these globs (`foo.bar.*`; `*` any run of characters, `?` one): a verdict is then one among them only. |
| `candidate_files` | array of string or null |  |  |  | Rank only types defined in a file matching one of these globs (`foo/bar/*.proto`); with `candidates`, a type matching either is one. |
| `field` | string or null |  |  |  | Decode only this field: field numbers, `3[2]/1` for the third occurrence of field 3, then its field 1 (`3` is `3[0]`). |
| `max_depth` | integer or null |  | `4` | minimum 0 | Levels decoded below the root; deeper messages are listed with `cut`. |
| `max_fields` | integer or null |  | `200` | minimum 0 | Fields per result; `cursor` continues. |
| `cursor` | string or null |  |  |  | The `cursor` of a previous result, with the same arguments. |
| `db` | string or null |  |  |  | The database for this call instead of the session's: a catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

- `BlobArg`: `path` (string or null), `base64` (string or null), `hex` (string or null). Bytes to read: exactly one of `path`, `base64` or `hex`.

## `findings`

List the nodes of a decoded message that another type fits better (mismatch: an unknown field or bytes holding a message, say) or as well (tie), each with its path for decode's `field`, its bytes, and the best types. Each node is scored against every type, so this costs more than decode; `max_nodes` and `cursor` pace it. `min_len` sweeps only nodes that large, so that the budget goes to them; `kind` lists only mismatches or ties, every node still scored.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `blob` | `BlobArg` | yes |  |  | The bytes: a file under the roots, a range or member of one, or the bytes themselves. |
| `type` | string or null |  |  |  | The message type, fully qualified; guessed when absent. |
| `candidates` | array of string or null |  |  |  | Rank only types whose full name matches one of these globs (`foo.bar.*`; `*` any run of characters, `?` one): a verdict is then one among them only. |
| `candidate_files` | array of string or null |  |  |  | Rank only types defined in a file matching one of these globs (`foo/bar/*.proto`); with `candidates`, a type matching either is one. |
| `field` | string or null |  |  |  | Sweep only this field and what is under it (field numbers, as in decode). |
| `max_nodes` | integer or null |  | `200` | minimum 0 | Nodes swept per result, outermost first; `cursor` continues. |
| `min_len` | integer or null |  |  | minimum 0 | Sweep only nodes of at least this many bytes (their payload): how to spend `max_nodes` on the large nodes rather than on small ones. |
| `max_len` | integer or null |  |  | minimum 0 | Sweep only nodes of at most this many bytes. |
| `kind` | string or null |  |  |  | List only this kind of finding, `mismatch` or `tie`. Every node is still scored: this shortens the answer, not the work. |
| `expand_unknown` | boolean or null |  | `false` |  | Sweep the nodes under a node with no type too; by default they are left out and its finding counts them as `collapsed` (`field` on it expands it one level). |
| `cursor` | string or null |  |  |  | The `cursor` of a previous result, with the same arguments. |
| `db` | string or null |  |  |  | The database for this call instead of the session's: a catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

- `BlobArg`: `path` (string or null), `base64` (string or null), `hex` (string or null). Bytes to read: exactly one of `path`, `base64` or `hex`.

## `guess_type`

Guess a protobuf blob's message type: candidates with their scores and counters, best first. The verdict is clear (one best type), ambiguous (`tied` types share the top score) or none (nothing fits). The result names the database that answered.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `blob` | `BlobArg` | yes |  |  | The bytes: a file under the roots, a range or member of one, or the bytes themselves. |
| `top` | integer or null |  | `5` | minimum 0 | How many candidates to list, best first. |
| `candidates` | array of string or null |  |  |  | Rank only types whose full name matches one of these globs (`foo.bar.*`; `*` any run of characters, `?` one): a verdict is then one among them only. |
| `candidate_files` | array of string or null |  |  |  | Rank only types defined in a file matching one of these globs (`foo/bar/*.proto`); with `candidates`, a type matching either is one. |
| `db` | string or null |  |  |  | The database for this call instead of the session's: a catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

- `BlobArg`: `path` (string or null), `base64` (string or null), `hex` (string or null). Bytes to read: exactly one of `path`, `base64` or `hex`.

## `guide`

How to use these tools, from the server's own guide, at its version: with no argument, the pages (agents: which tool for which question, outcomes, pitfalls; recipes: worked sequences of calls; concepts; glossary) and their sections; with `page`, and optionally `section`, that text in Markdown. A long page continues with `cursor`. Links in the pages read guide:PAGE#SECTION, which `page` takes as it is.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `page` | string or null |  |  |  | A page's name, as the list (a call with no argument) gives it; or a link as the pages write it, `guide:PAGE#SECTION`. Absent: the list of pages and their sections. |
| `section` | string or null |  |  |  | A section's anchor, as the list gives it: that section and its subsections only. |
| `cursor` | string or null |  |  |  | The `cursor` of a previous result, with the same `page` and `section`. |

## `hints`

Say what each executable tells about where its descriptors come from, as `git seriate-fdp hints` (experimental): for Go, the generated .pb.go paths (module and version), the Go package registering each .proto, and the old generators' descriptor variables; for C++, the .proto files whose descriptor tables it holds and the generated .pb.cc files. One object per file; `go` or `cpp` is null when none is found.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `paths` | array of string | yes |  |  | Executables under the server's roots, of any size; a relative path is relative to the server's first root. |

## `is_canonical`

Say whether a protobuf blob is canonically encoded, as `prototext is-canonical`: `canonical`, and each kind of anomaly found with its count (overhanging bytes, out-of-range field numbers, truncation, wire and schema type mismatches, ...). The type is the one given, else a clear guess, else none: the wire anomalies need no schema.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `blob` | `BlobArg` | yes |  |  | The bytes: a file under the roots, a range or member of one, or the bytes themselves. |
| `type` | string or null |  |  |  | The message type, fully qualified; guessed when absent and the database has a scoring graph, else the blob is read without one. |
| `db` | string or null |  |  |  | The database for this call instead of the session's: a catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

- `BlobArg`: `path` (string or null), `base64` (string or null), `hex` (string or null). Bytes to read: exactly one of `path`, `base64` or `hex`.

## `scan`

Find the protobuf descriptors (FileDescriptorProto) embedded in a binary, as protoscan: each one's file name and its place, FILE@ORIGIN, which guess_type, decode and findings take back. With `inflate`, also inside zip, gzip and zstd members, Java class files and Python modules, with the members read and those skipped. A whole file of any size; this runs beside the other tools, under the long deadline.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `path` | string or null |  |  |  | A whole file under the server's roots, of any size; a relative path is relative to the server's first root. Or give `base64` or `hex`. |
| `base64` | string or null |  |  |  | The bytes in base64. |
| `hex` | string or null |  |  |  | The bytes in hexadecimal; spaces are ignored. |
| `inflate` | boolean or null |  | `false` |  | Look into zip, gzip and zstd members, Java class files and Python modules too, nested up to 3 deep. |
| `max_member` | integer or null |  | `256` | minimum 0 | With `inflate`, the most one member may inflate to, in MiB. |
| `max_total` | integer or null |  | `1024` | minimum 0 | With `inflate`, the most the input may inflate to in all, in MiB. |
| `limit` | integer or null |  | `500` | minimum 0 | Descriptors per result; `cursor` continues. |
| `cursor` | string or null |  |  |  | The `cursor` of a previous result, with the same arguments. |

## `score_type`

Score a protobuf blob against one type, as `prototext score`: the score and its counters (matched, unknown, out of range, non-canonical, mismatches, truncated, packing), or `vetoed` when the type can't hold it. guess_type ranks every type; this answers for the one named.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `blob` | `BlobArg` | yes |  |  | The bytes: a file under the roots, a range or member of one, or the bytes themselves. |
| `type` | string | yes |  |  | The message type to score the blob against, fully qualified. |
| `expand_any` | boolean or null |  | `true` |  | Expand `google.protobuf.Any` payloads by their type URL. |
| `packing_penalty` | boolean or null |  | `true` |  | Count records whose encoding contradicts their declared packing. |
| `db` | string or null |  |  |  | The database for this call instead of the session's: a catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

- `BlobArg`: `path` (string or null), `base64` (string or null), `hex` (string or null). Bytes to read: exactly one of `path`, `base64` or `hex`.

## `show_type`

Describe a message or enum type of the database: its fields or values, nested types, the extensions this database knows (with their files), and the types it uses, beyond the first level by name and field count. A short name matching several types returns their full names.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `type` | string | yes |  |  | A type's full name, or a short name. |
| `depth` | integer or null |  | `1` | minimum 0 | Levels of referenced types to describe too: the first in full, the others by name and field count. |
| `db` | string or null |  |  |  | The database for this call instead of the session's: a catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

## `store_accept`

Preview `git seriate-fdp accept --dry-run`: the undecided snapshots the identities or globs name, each with the commit that would be accepted. Nothing is recorded.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `identities` | array of string | yes |  |  | The undecided snapshots to accept, by identity or glob. |
| `reason` | string | yes |  |  | Why, as the record would keep it. |

## `store_advise`

Advise on a store, as `git seriate-fdp advise --json`: the problems found, the fixups proposed and the producers. With `check_dir`, say instead whether the fixups.yaml and STATUS.md there are stale.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `into` | string or null |  |  |  | The history, or one of its lineages as HISTORY/LINEAGE; the current branch's when absent. |
| `lineages` | array of string or null |  |  |  | Over a history, the lineages combined, in order; `default` alone when absent. |
| `check_dir` | string or null |  |  |  | A directory under the roots holding a fixups.yaml and STATUS.md written earlier: say whether they are stale. |
| `report` | string or null |  |  |  | A protoback build report under the roots, read back: what the build found that the analysis didn't foresee. |

## `store_compact`

Preview `git seriate-fdp compact --dry-run`: per lineage, the commits older than the cutoff it would drop, reduce, convert or mark, and the snapshots it would delete. Nothing is written.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `cutoff` | string | yes |  |  | The cutoff date (YYYY-MM-DD): commits older are compacted. |
| `into` | string or null |  |  |  | The history; the current branch's when absent. |
| `level` | integer or null |  | `1` | minimum 0, maximum 255 | How much to compact, 1 or more. |

## `store_forget`

Preview `git seriate-fdp forget --dry-run`: the snapshots it would forget, those it would delete, the lineages it would empty and rewrite, and the record keeping them. Nothing is written.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `identities` | array of string | yes |  |  | The snapshots to forget, by identity or glob. |
| `reason` | string | yes |  |  | Why, as the record would keep it. |
| `into` | string or null |  |  |  | The history; the current branch's when absent. |

## `store_lineage_list`

List the lineage statements in force in a store, each snapshot's identity and lineage, as `git seriate-fdp lineage list`; `lineage` keeps one.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `lineage` | string or null |  |  |  | Only this lineage's statements. |

## `store_lineage_set`

Preview `git seriate-fdp lineage set --dry-run`: which snapshots would change lineage, from what to what, and which are already stated so. Nothing is recorded.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `lineage` | string | yes |  |  | The lineage to state the snapshots in. |
| `identities` | array of string | yes |  |  | The snapshots' identities. |

## `store_lineage_unset`

Preview `git seriate-fdp lineage unset --dry-run`: which snapshots would go back to the default lineage. Nothing is recorded.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `identities` | array of string | yes |  |  | The snapshots' identities. |

## `store_list`

List a seriation store's snapshots, as `git seriate-fdp list`, or with `record_only` those whose items were dropped.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `record_only` | boolean or null |  | `false` |  | The record-only snapshots instead: those whose items were dropped. |

## `store_migrate`

Preview `git seriate-fdp migrate --dry-run`: the snapshots of the former layout it would move, and with `history`, the branch it would write. Nothing is written.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `history` | string or null |  |  |  | A history of the former layout to migrate too. |
| `into` | string or null |  |  |  | With `history`, the new history's name. |

## `store_prune`

Preview `git seriate-fdp prune --dry-run`: the snapshots a glob (or `all`) would delete, each said held by a history or not, and the raw forms lost. Nothing is deleted.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `glob` | string or null |  |  |  | The snapshots whose identity matches this glob; or give `all`. |
| `all` | boolean or null |  | `false` |  | Every snapshot. |
| `record_only` | boolean or null |  | `false` |  | Only the record-only snapshots. |

## `store_retention`

Say which snapshots of a store keep source-only options and which strip them, as `git seriate-fdp retention --states`: each snapshot's state (keeps, strips, unknown), lineage, twins, traces and first evidence. Only `keeps` is stable as the store grows.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |

## `store_roots`

Say which lineages of a store's history `git seriate-fdp roots` would combine, in order, and which it leaves out with their tips' numbers of files. No directory is written.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `into` | string or null |  |  |  | The history; the current branch's when absent. |
| `lineages` | array of string or null |  |  |  | The lineages to combine, in order; `default` alone when absent. |

## `store_score`

Score a store's order, as `git seriate-fdp score`: per lineage of the history (or for the snapshots given, in that order), the edge and interleaving scores, tau, and the comparisons made. Nothing is written.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `into` | string or null |  |  |  | The history; the current branch's when absent. |
| `lineage` | string or null |  |  |  | Only this lineage of the history. |
| `identities` | array of string or null |  |  |  | These snapshots, in this order, instead of the history's lineages. |
| `comparator` | string or null |  |  |  | The comparator, by name; the front end's default when absent. |
| `window` | string or null |  | `"30"` |  | The window, in days, or `none` for every pair. |

## `store_settle`

Preview `git seriate-fdp settle --dry-run` on a store: per lineage, the order the sort returns, the snapshots it would write and the commits it would replay, the moves between lineages, and the command line's report. Nothing is written; this can take minutes on a large store.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `store` | string | yes |  |  | A seriation store: a repository under the server's roots, as `git seriate-fdp` writes it; a relative path is relative to the server's first root. |
| `into` | string or null |  |  |  | The history branch; the current one when absent. |
| `cutoff` | string or null |  |  |  | The cutoff, a date (YYYY-MM-DD), or `none` for no cutoff; chosen from the history when absent. |
| `settling_days` | integer or null |  | `60` | minimum 0 | The settling window, in days. |
| `verify_canon` | boolean or null |  | `false` |  | Canonicalize every item, trusting no history commit, and list each one a commit claims canonical that isn't. |
| `stats` | boolean or null |  | `false` |  | Add the sort's statistics, as `settle --stats` prints them. |
| `comparator` | string or null |  |  |  | The comparator, by name; the front end's default when absent. |
| `window` | string or null |  | `"30"` |  | The window, in days, or `none` for every pair. |
| `identities` | array of string or null |  |  |  | The snapshots to settle; every one not yet in the history when absent. |

## `use_db`

Choose the database calls without `db` use from now on: a catalog entry's name, or a path under the roots. It is loaded now, so a wrong one fails here, naming the value given, the absolute path and the root, and the answer says whether its scoring graph is there. A failure keeps the previous choice.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `db` | string | yes |  |  | A catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

