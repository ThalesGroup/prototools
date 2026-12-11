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

The examples use the fixtures of the guide and two more:
- `service`, a program (an ELF file) whose read-only data, at virtual
  address 0x400100, holds an Order;
- `app.jar`, a zip holding the schema's descriptors, compressed.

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

On the command line: no command maps addresses. `prototext decode`
reads a place.

## 2. The schemas inside a compressed member

A program ships its descriptors in an archive. `scan` with `inflate`
looks into zip, gzip and zstd members and Java class files, and gives
each descriptor's place through the member:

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
