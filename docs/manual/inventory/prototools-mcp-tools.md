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
| `blob` | `BlobArg` | yes |  |  |  |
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
| `blob` | `BlobArg` | yes |  |  |  |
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
| `blob` | `BlobArg` | yes |  |  |  |
| `top` | integer or null |  | `5` | minimum 0 | How many candidates to list, best first. |
| `candidates` | array of string or null |  |  |  | Rank only types whose full name matches one of these globs (`foo.bar.*`; `*` any run of characters, `?` one): a verdict is then one among them only. |
| `candidate_files` | array of string or null |  |  |  | Rank only types defined in a file matching one of these globs (`foo/bar/*.proto`); with `candidates`, a type matching either is one. |
| `db` | string or null |  |  |  | The database for this call instead of the session's: a catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

- `BlobArg`: `path` (string or null), `base64` (string or null), `hex` (string or null). Bytes to read: exactly one of `path`, `base64` or `hex`.

## `show_type`

Describe a message or enum type of the database: its fields or values, nested types, the extensions this database knows (with their files), and the types it uses, beyond the first level by name and field count. A short name matching several types returns their full names.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `type` | string | yes |  |  | A type's full name, or a short name. |
| `depth` | integer or null |  | `1` | minimum 0 | Levels of referenced types to describe too: the first in full, the others by name and field count. |
| `db` | string or null |  |  |  | The database for this call instead of the session's: a catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

## `use_db`

Choose the database calls without `db` use from now on: a catalog entry's name, or a path under the roots. It is loaded now, so a wrong one fails here, naming the value given, the absolute path and the root, and the answer says whether its scoring graph is there. A failure keeps the previous choice.

| parameter | type | required | default | bounds | help |
|---|---|---|---|---|---|
| `db` | string | yes |  |  | A catalog entry's name, or a descriptor set or a directory as `protoback --db-out` writes it (a relative path is relative to the server's first root). |

