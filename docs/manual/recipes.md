<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# Recipes

Each recipe answers one question with the server's tools: the calls, in
order, and what to read in each result. They complete the
[agents' chapter](agents.md), which says what an answer looks like, and
the [server's tutorial](guide/3-the-server.md), which shows every tool
once. The command that does the same on the command line is named under
each recipe; its [reference page](reference/) has its options.

The examples use the fixtures of the guide and three more:
- `service`, a program (an ELF file) whose read-only data, at virtual
  address 0x400100, holds an Order;
- `app.jar`, a zip holding the schema's descriptors, compressed;
- `twocopies`, a program holding its schema twice, two versions of it.

The database is the one chapter 1 builds from the program `app-v3`:

```console
$ protoscan --out-dir found app-v3
shop/address.proto
shop/order.proto
$ protoback -I found --db-out shop.db
```

## 1. From a disassembler's address to a message

A disassembler shows the code reading 65 bytes at 0x400100. Which file
bytes are they, and what message do they hold?

```mcp
$ prototools-mcp --root . --db shop.db
> address_range {"path": "service", "vaddr": "0x400100", "len": 65}
{
  "range": "./service@256..321",
  "segment": {
    "vaddr": "0x400000",
    "offset": 0,
    "file_size": 344
  },
  "section": ".rodata",
  "note": "the bytes as they are in the file, not as loaded and relocated"
}
> guess_type {"blob": {"path": "service@256..321"}, "top": 2}
{
  "verdict": "clear",
...
  "tied": 1,
  "candidates": [
    {
      "type": "shop.Order",
      "score": 13,
      "matched": 13,
...
    }
  ],
...
}
> decode {"blob": {"path": "service@256..321"}, "max_depth": 0}
{
...
  "type": "shop.Order",
...
  "fields": [
    {
      "path": "1",
      "depth": 0,
      "number": 1,
      "wire_type": "varint",
      "at": [
        0,
        3
      ],
      "name": "id",
      "type": "uint64",
      "value": 1042
    },
    {
      "path": "2",
      "depth": 0,
      "number": 2,
      "wire_type": "len",
      "at": [
        3,
        8
      ],
      "name": "customer",
      "type": "string",
      "value": "Ada"
    },
    {
      "path": "3",
      "depth": 0,
      "number": 3,
      "wire_type": "len",
      "at": [
        8,
        41
      ],
      "name": "ship_to",
      "type": "shop.Address",
      "fields": 3,
      "cut": true,
      "payload": "./service@266..297"
    },
    {
      "path": "4[0]",
      "depth": 0,
      "number": 4,
      "wire_type": "len",
      "at": [
        41,
        53
      ],
      "name": "items",
      "type": "shop.Item",
      "fields": 2,
      "cut": true,
      "payload": "./service@299..309"
    },
    {
      "path": "4[1]",
      "depth": 0,
      "number": 4,
      "wire_type": "len",
      "at": [
        53,
        63
      ],
      "name": "items",
      "type": "shop.Item",
      "fields": 2,
      "cut": true,
      "payload": "./service@311..319"
    },
    {
      "path": "5",
      "depth": 0,
      "number": 5,
      "wire_type": "varint",
      "at": [
        63,
        65
      ],
      "name": "status",
      "type": "shop.Status",
      "value": {
        "number": 1,
        "name": "STATUS_PAID"
      }
    }
  ],
  "truncated": false,
  "verdict": "clear"
}
```

`address_range` gives the `range`, a place, and the section it lies in.
The place is passed, as it is, to `guess_type`, then to `decode`.

Many addresses go in one call, with `ranges`. An address no segment
holds is reported in its place, and the others are still answered:

```mcp
$ prototools-mcp --root . --db shop.db
> address_range {"path": "service", "ranges": [{"vaddr": "0x400100", "len": 3}, {"vaddr": "0x500000", "len": 8}]}
{
  "ranges": [
    {
      "range": "./service@256..259",
      "segment": {
        "vaddr": "0x400000",
        "offset": 0,
        "file_size": 344
      },
      "section": ".rodata"
    },
    {
      "vaddr": "0x500000",
      "len": 8,
      "error": "no loadable segment holds address 0x500000"
    }
  ],
  "note": "the bytes as they are in the file, not as loaded and relocated"
}
```

What the address alone doesn't give:
- **The length** comes from the code that uses the bytes, a length passed
  beside the pointer, not from a guess: a few bytes too many or too few
  make a decode fail, or end it on a field that isn't there.
- **A table of embedded files** (name, pointer, size) may store a NUL byte
  after each file that its size doesn't count. With that byte, the blob
  ends in a stray field 0, or is truncated.
- **Many blobs at once:** read the table of pointers, then convert every
  pointer in one call with `ranges`.
- **A pointer read from the file** may not be the address the program
  uses: relocations aren't applied in the file, and depending on how the
  program was linked, the slot holds the link-time address or nothing.
  Take the value the disassembler shows.
- **Bytes not in the file** (`.bss`, data built at load time, bytes
  patched in the disassembler) are dumped from the disassembler to a
  file under the server's root first, then read as any file.
- **Two views of one file:** a disassembler running in a sandbox may see
  the workspace at another path than the server and the shell. A place
  names the file as the server sees it.

On the command line: no command maps addresses. `prototext decode`
reads a place.

## 2. The schemas inside a compressed member

A program ships its descriptors in an archive. `scan` with `inflate`
looks into zip, gzip and zstd members, Java class files and Python
modules (protoc's `_pb2.py`, whose literals hold the descriptors), and
gives each descriptor's place through the member:

```mcp
$ prototools-mcp --root . --db shop.db
> scan {"path": "app.jar", "inflate": true}
{
  "source": "app.jar",
  "len": 605,
  "found": 2,
  "descriptors": [
    {
      "name": "shop/address.proto",
      "place": "app.jar@zip@0!assets/schema.pb!2..124"
    },
    {
      "name": "shop/order.proto",
      "place": "app.jar@zip@0!assets/schema.pb!127..470"
    }
  ],
  "members": {
    "zip": 2,
    "gzip": 0,
    "zstd": 0,
    "class": 0,
    "python": 0,
    "skipped": 0
  },
  "skipped": []
}
> decode {"blob": {"path": "app.jar@zip@0!assets/schema.pb!2..124"}, "type": "google.protobuf.FileDescriptorProto", "max_depth": 0}
{
...
  "type": "google.protobuf.FileDescriptorProto",
...
  "fields": [
    {
      "path": "1",
      "depth": 0,
      "number": 1,
      "wire_type": "len",
      "at": [
        0,
        20
      ],
      "name": "name",
      "type": "string",
      "value": "shop/address.proto"
    },
    {
      "path": "2",
      "depth": 0,
      "number": 2,
      "wire_type": "len",
      "at": [
        20,
        26
      ],
      "name": "package",
      "type": "string",
      "value": "shop"
    },
    {
      "path": "4",
      "depth": 0,
      "number": 4,
      "wire_type": "len",
      "at": [
        26,
        114
      ],
      "name": "message_type",
      "type": "google.protobuf.DescriptorProto",
      "fields": 4,
      "cut": true,
      "payload": "./app.jar@zip@0!assets/schema.pb!30..116"
    },
    {
      "path": "12",
      "depth": 0,
      "number": 12,
      "wire_type": "len",
      "at": [
        114,
        122
      ],
      "name": "syntax",
      "type": "string",
      "value": "proto3"
    }
  ],
  "truncated": false
}
```

To decode the program's messages with its own schema, the operator
builds a database from what `scan` found, and names it to the server:

```console
$ protoscan --inflate --out-dir from-jar app.jar
shop/address.proto
shop/order.proto
$ protoback -I from-jar --db-out jar.db
```

A program built with several runtimes may hold its schema several
times, and the copies may differ: one runtime keeps what another strips.
protoscan keeps every copy whose bytes differ, the second as `~2`:

```console
$ protoscan --out-dir two twocopies
shop/address.proto
shop/order.proto
shop/address.proto
shop/order.proto
$ find two -name '*.pb' | sort
two/shop/address.pb
two/shop/order.pb
two/shop/order~2.pb
```

protoback keeps one file per name, the first it reads, and says which
it set aside (W7):

```console stderr
$ protoback -I two --db-out two.db
Warning [W7]: two/shop/order~2.pb: definition of file:shop/order.proto shadowed by two/shop/order.pb
...
```

To choose the other copy, put it in a directory of its own and give that
directory first: the first `-I` root wins.

```console stderr
$ mkdir -p v3/shop && mv two/shop/order~2.pb v3/shop/order.pb
$ protoback -I v3 -I two --db-out v3.db
Warning [W7]: two/shop/order.pb: definition of file:shop/order.proto shadowed by v3/shop/order.pb
...
```

Also:
- **Members with no magic number:** brotli streams and raw Snappy blocks
  can't be found by `inflate`. Where their offset is known, the places
  `FILE@brotli@N` and `FILE@snappy@N` read them, as `FILE@zstd@N` reads
  a zstd frame.
- **A descriptor package of its own:** an organization may compile its
  own `descriptor.proto` under another package. Its embedded descriptors
  then decode as that package's `FileDescriptorProto`, not as
  `google.protobuf.FileDescriptorProto`.

On the command line: `protoscan --inflate --origin`.

## 3. A guess refused

Five bytes, a single string field, fit two types equally well:

```mcp
$ prototools-mcp --root . --db shop.db
> guess_type {"blob": {"hex": "0a03416461"}}
{
  "verdict": "ambiguous",
...
  "tied": 2,
  "candidates": [
    {
      "type": "shop.Address",
      "score": 1,
      "matched": 1,
...
    },
    {
      "type": "shop.Item",
      "score": 1,
      "matched": 1,
...
    }
  ],
...
}
> guess_type {"blob": {"hex": "0a03416461"}, "candidates": ["shop.Address"]}
{
  "verdict": "clear",
...
  "tied": 1,
  "candidates": [
    {
      "type": "shop.Address",
      "score": 1,
      "matched": 1,
...
    }
  ],
...
  "restricted_to": {
    "patterns": [
      "shop.Address"
    ],
    "types": 1
  },
...
}
> decode {"blob": {"hex": "0a03416461"}, "type": "shop.Item"}
{
...
  "type": "shop.Item",
...
  "fields": [
    {
      "path": "1",
      "depth": 0,
      "number": 1,
      "wire_type": "len",
      "at": [
        0,
        5
      ],
      "name": "sku",
      "type": "string",
      "value": "Ada"
    }
  ],
  "truncated": false
}
```

The verdict `ambiguous` lists the tied types. What the context says
decides: `candidates` limits the guess to the types it allows (`*`
globs), or `type` decodes as a type chosen. The guess is not retried
unchanged: the same bytes give the same tie.

On the command line: `prototext list-schemas`, then `prototext decode
--type`.

## 4. One field, and what it holds

`field` decodes one field and what lies under it. A field that holds a
message gives its `payload` as a place, which can be guessed or decoded
on its own:

```mcp
$ prototools-mcp --root . --db shop.db
> decode {"blob": {"path": "order.binpb"}, "field": "3", "max_depth": 0}
{
...
  "type": "shop.Order",
...
  "fields": [
    {
      "path": "3",
      "depth": 0,
      "number": 3,
      "wire_type": "len",
      "at": [
        8,
        41
      ],
      "name": "ship_to",
      "type": "shop.Address",
      "fields": 3,
      "cut": true,
      "payload": "./order.binpb@10..41"
    }
  ],
  "truncated": false,
  "verdict": "clear"
}
> guess_type {"blob": {"path": "order.binpb@10..41"}, "top": 1}
{
  "verdict": "clear",
...
  "tied": 1,
  "candidates": [
    {
      "type": "shop.Address",
      "score": 3,
      "matched": 3,
...
    }
  ],
...
}
```

`3[1]/2` would be field 2 of the second occurrence of field 3.

On the command line: `prototext decode` on the place.

## 5. The rest of a long answer

A result cut to fit says so: `truncated`, and a `cursor`. The same call
with the `cursor` gives what follows:

```mcp
$ prototools-mcp --root . --db shop.db
> decode {"blob": {"path": "order.binpb"}, "max_fields": 2}
{
...
  "type": "shop.Order",
...
  "fields": [
    {
      "path": "1",
      "depth": 0,
      "number": 1,
      "wire_type": "varint",
      "at": [
        0,
        3
      ],
      "name": "id",
      "type": "uint64",
      "value": 1042
    },
    {
      "path": "2",
      "depth": 0,
      "number": 2,
      "wire_type": "len",
      "at": [
        3,
        8
      ],
      "name": "customer",
      "type": "string",
      "value": "Ada"
    }
  ],
  "truncated": true,
  "verdict": "clear",
  "cursor": "2.3bf9342b020f1c42",
  "remaining": 11
}
> decode {"blob": {"path": "order.binpb"}, "max_fields": 2, "cursor": "2.3bf9342b020f1c42"}
{
...
  "type": "shop.Order",
...
  "fields": [
    {
      "path": "3",
      "depth": 0,
      "number": 3,
      "wire_type": "len",
      "at": [
        8,
        41
      ],
      "name": "ship_to",
      "type": "shop.Address",
      "fields": 3,
      "payload": "./order.binpb@10..41"
    },
    {
      "path": "3/1",
      "depth": 1,
      "number": 1,
      "wire_type": "len",
      "at": [
        10,
        28
      ],
      "name": "street",
      "type": "string",
      "value": "12 Rue des Lilas"
    }
  ],
  "truncated": true,
  "verdict": "clear",
  "cursor": "4.3bf9342b020f1c42",
  "remaining": 9
}
```

The cursor belongs to its call: with another blob, `type`, `field`,
`max_depth` or `db`, it is refused. `max_fields` may change, for larger
pages.

## 6. How much a verdict is worth

`clear` says that one type fits better than every other, not that it
fits much. Two bytes, a single varint, are guessed `clear`:

```mcp
$ prototools-mcp --root . --db shop.db
> guess_type {"blob": {"hex": "0801"}, "top": 1}
{
  "verdict": "clear",
...
  "tied": 1,
  "candidates": [
    {
      "type": "shop.Order",
      "score": 1,
      "matched": 1,
...
    }
  ],
...
}
> score_type {"blob": {"path": "order.binpb"}, "type": "shop.Order"}
{
...
  "type": "shop.Order",
...
  "score": 13,
  "matched": 13,
...
}
```

One field matched, against 13 for the encoded Order. Read `matched`
against the blob's `len`: a few fields on a short blob say little, and
the context (where the bytes are, what reads them) must confirm the
type.

On the command line: `prototext score`.

## 7. Narrowing a guess further

A guess refused (recipe 3) narrows in this order:
1. **The program's own database.** A blob a program reads is almost
   always of a type the program links: a database built from its own
   descriptors (recipe 2) has far fewer types to tie.
2. **Names near the blob:** an embedded file name, a symbol, a string.
   They point to the files that may define its type.
3. **`candidate_files`,** a glob on the files that define the types,
   which is what such names give; `candidates` globs type names.
4. **`score_type` on the finalists.**

```mcp
$ prototools-mcp --root . --db shop.db
> guess_type {"blob": {"hex": "0a03416461"}, "candidate_files": ["shop/address.proto"]}
{
  "verdict": "clear",
...
  "tied": 1,
  "candidates": [
    {
      "type": "shop.Address",
      "score": 1,
      "matched": 1,
      "unknown": 0,
...
      "mismatches": 0,
...
    }
  ],
...
  "vetoed": 0,
  "restricted_to": {
    "patterns": [
      "shop/address.proto"
    ],
...
  },
...
}
> score_type {"blob": {"path": "order.binpb@10..41"}, "type": "shop.Address"}
{
...
  "type": "shop.Address",
...
  "vetoed": false,
  "score": 3,
  "matched": 3,
  "unknown": 0,
...
  "mismatches": 0,
...
}
> score_type {"blob": {"path": "order.binpb@10..41"}, "type": "shop.Item"}
{
...
  "type": "shop.Item",
...
  "vetoed": true
}
```

The type to look for has no `unknown` field and no `mismatches`: here,
the Address. Scored as an Item, the same bytes are `vetoed`: an Item
can't hold them.

On the command line: `prototext list-schemas --candidate-files`, then
`prototext score --type`.

## 8. `findings` on a message with unknown parts

`findings` scores every message nested in a blob against the types the
database holds, and reports those another type fits better. On a large
message:
- most findings are small nested messages that tie with many types; the
  mismatches are what usually matters;
- `min_len` skips small messages **before** scoring them, so the budget
  goes to the larger ones; `kind: "mismatch"` only filters the list,
  after every message in range is scored;
- `field` sweeps one subtree, and `max_nodes` bounds the list.

A field the type doesn't declare, holding a message, is one finding:
what lies under it is counted in `collapsed`, not swept.

```mcp
$ prototools-mcp --root . --db shop.db
> findings {"blob": {"hex": "08920812034164614a0d0a034164611a060a044c796f6e"}, "type": "shop.Order"}
{
...
  "type": "shop.Order",
...
  "swept": 2,
  "findings": [
    {
      "path": "9",
...
      "kind": "mismatch",
      "current_type": null,
...
      "best_types": [
        "shop.Address"
      ],
      "best_score": 2,
      "tie_count": 1,
      "collapsed": 3
    }
  ],
  "collapsed": 3
}
> findings {"blob": {"hex": "08920812034164614a0d0a034164611a060a044c796f6e"}, "type": "shop.Order", "field": "9"}
{
...
  "type": "shop.Order",
...
  "swept": 3,
  "findings": [
    {
      "path": "9",
...
      "kind": "mismatch",
      "current_type": null,
...
      "best_types": [
        "shop.Address"
      ],
      "best_score": 2,
      "tie_count": 1
    },
    {
      "path": "9/3",
...
      "kind": "mismatch",
      "current_type": null,
...
      "best_types": [
        "shop.Address",
        "shop.Item"
      ],
      "best_score": 1,
      "tie_count": 2,
      "collapsed": 1
    }
  ],
  "collapsed": 1
}
> findings {"blob": {"hex": "08920812034164614a0d0a034164611a060a044c796f6e"}, "type": "shop.Order", "expand_unknown": true}
{
...
  "type": "shop.Order",
...
  "swept": 5,
  "findings": [
    {
      "path": "9",
...
      "kind": "mismatch",
      "current_type": null,
...
      "best_types": [
        "shop.Address"
      ],
      "best_score": 2,
      "tie_count": 1
    },
    {
      "path": "9/3",
...
      "kind": "mismatch",
      "current_type": null,
...
      "best_types": [
        "shop.Address",
        "shop.Item"
      ],
      "best_score": 1,
      "tie_count": 2
    }
  ]
}
```

`field` set to the unknown field's path opens it one level: an unknown
message under it is collapsed in turn. `expand_unknown` sweeps every
level.

On the command line: `protolens findings`.

## 9. One database against another

A field shown as `unknown` may be a gap in the database, not wrong
bytes: a file left out, or an older version of it. Scoring the same
bytes with two databases shows which fields only one of them knows.
The first build's database, beside the newest:

```console
$ protoscan --out-dir found-v1 app-v1
shop/address.proto
shop/order.proto
$ protoback -I found-v1 --db-out old.db
$ printf '[db.newest]\npath = "shop.db"\n[db.first]\npath = "old.db"\n' > catalog.toml
```

```mcp
$ prototools-mcp --root . --catalog catalog.toml
> score_type {"blob": {"path": "order.binpb"}, "type": "shop.Order", "db": "first"}
{
  "database": {
...
    "catalog_name": "first"
  },
  "type": "shop.Order",
...
  "vetoed": false,
  "score": -9,
  "matched": 11,
  "unknown": 2,
...
  "mismatches": 0,
...
}
> score_type {"blob": {"path": "order.binpb"}, "type": "shop.Order", "db": "newest"}
{
  "database": {
...
    "catalog_name": "newest"
  },
  "type": "shop.Order",
...
  "vetoed": false,
  "score": 13,
  "matched": 13,
  "unknown": 0,
...
  "mismatches": 0,
...
}
```

The first build's Order doesn't know `status`, nor its Address
`postal_code`: two fields `unknown`, where the newest database knows
them all. Fields only a larger database knows are ones the program
doesn't compile in: another system reads or writes them.

Extensions work the same way: `show_type` on an extended type lists every
extension the database knows, with its number and the file that defines
it. A program's own database knows only the extensions the program links;
for the others, ask a larger database.

On the command line: `prototext score`, with `--db` naming each
database.
