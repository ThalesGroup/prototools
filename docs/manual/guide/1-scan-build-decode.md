<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 1. From a program to a decoded message

You have a program, and a message it wrote, and no `.proto` files. This
chapter recovers the schema the program carries, builds a database from
it, and decodes the message, then decodes it again with an older
program's schema to see what that one lacks.

The files, in the manual's fixtures:

- `app-v1`, `app-v2`, `app-v3`: three builds of a program, each holding
  the descriptors of its `.proto` files, as a compiled program does;
- `order.binpb`: a message the newest build wrote.

Each command below runs in our checks, and its output is what it
printed there.

## Find the descriptors

protoscan reads a file and lists the `FileDescriptorProto`s in it: a
program built from `.proto` files keeps one per file, so that it can
describe its messages at run time.

```console
$ protoscan --origin app-v3
shop/address.proto	90..212
shop/order.proto	215..558
```

Each line is a file's name and its *origin*: where its bytes are, as
`START..END`. Any tool takes a file and an origin as its input, as
`app-v3@90..212`.

Write them out, with an index of where each came from:

```console
$ protoscan --out-dir found --origins-out found.tsv app-v3
$ cat found.tsv
shop/address.proto	90..212	shop/address.pb
shop/order.proto	215..558	shop/order.pb
```

## Build a database

protoback reads the descriptors and writes the `.proto` files back, or,
with `--db-out`, a *database*: the descriptors, and a scoring graph that
lets the other tools guess a message's type from its bytes alone.

```console
$ protoback -I found --db-out shop.db
$ ls shop.db
db.desc
hopcroft.rkyv
index.rkyv
proto
```

`shop.db/proto` holds the rebuilt `.proto` files.

## Guess the type, then decode

A message on the wire carries field numbers and wire types, not its
type's name. `list-schemas` scores the bytes against every type of the
database, best first:

```console
$ prototext --db shop.db list-schemas order.binpb
- path: ./order.binpb
  types:
  - type: shop.Order
    score: 13
```

`decode` guesses the same way when no type is given, and says which it
chose. Each line's annotation (`#@`) is how the field was read: its type
and number.

```console
$ prototext --db shop.db decode order.binpb
#@ prototext: protoc
# Type: shop.Order
# Score: 13  (matched: 13)

id: 1042  #@ uint64 = 1
customer: "Ada"  #@ string = 2
ship_to {  #@ Address = 3
 street: "12 Rue des Lilas"  #@ string = 1
 city: "Lyon"  #@ string = 2
 postal_code: "69003"  #@ string = 3
}
items {  #@ repeated Item = 4
 sku: "BK-101"  #@ string = 1
 quantity: 2  #@ uint32 = 2
}
items {  #@ repeated Item = 4
 sku: "PN-7"  #@ string = 1
 quantity: 1  #@ uint32 = 2
}
status: STATUS_PAID  #@ Status(1) = 5
```

For protoc's own text format, with no annotations:

```console
$ prototext --db shop.db decode --type shop.Order --no-annotations order.binpb
id: 1042
customer: "Ada"
ship_to {
 street: "12 Rue des Lilas"
 city: "Lyon"
 postal_code: "69003"
}
items {
 sku: "BK-101"
 quantity: 2
}
items {
 sku: "PN-7"
 quantity: 1
}
status: STATUS_PAID
```

Without a database, `--raw` shows the bytes as they are: field numbers
and wire types.

```console
$ prototext decode --raw order.binpb
#@ prototext: protoc
1: 1042  #@ varint
2: "Ada"  #@ string
3 {  #@ message
 1: "12 Rue des Lilas"  #@ string
 2: "Lyon"  #@ string
 3: "69003"  #@ string
}
4 {  #@ message
 1: "BK-101"  #@ string
 2: 2  #@ varint
}
4 {  #@ message
 1: "PN-7"  #@ string
 2: 1  #@ varint
}
5: 1  #@ varint
```

The text encodes back to the same bytes:

```console
$ prototext --db shop.db decode --type shop.Order order.binpb > order.pb
$ prototext encode order.pb -o again.binpb
$ cmp again.binpb order.binpb && echo same
same
```

## Score one type, check the encoding

`score` answers for one type:

```console
$ prototext --db shop.db score --type shop.Order order.binpb
- path: ./order.binpb
  score: 13
  matches: 13
  unknowns: 0
  out_of_range: 0
  non_canonical: 0
  mismatches: 0
  truncated: 0
  packing: 0
```

`is-canonical` says whether the bytes are encoded as protobuf's own
libraries would encode them; a message edited by hand, or crafted,
often isn't. It exits 1 when they aren't.

```console
$ prototext --db shop.db is-canonical order.binpb
./order.binpb: canonical
```

## An older schema

Build a database from the oldest program, and decode the same message:

```console
$ protoscan --out-dir old --origins-out old.tsv app-v1
$ protoback -I old --db-out old.db
```

The guess is refused: `shop.Order` is the best type, but its score is
below the threshold, 0, since the old schema doesn't know two of the
fields. Standard output is empty, and the report is on standard error:

```console stderr
$ prototext --db old.db decode order.binpb
warning: type inference issues:
- path: ./order.binpb
  below_min_score: 0
  types:
  - type: shop.Order
    score: -9
```

A script asks for `--strict`, which makes a refused guess exit 3:

```console exit=3
$ prototext --db old.db decode --strict order.binpb
```

Naming the type shows what the old schema lacks: fields 3 of `ship_to`
and 5 of the order, shown by number.

```console
$ prototext --db old.db decode --type shop.Order order.binpb
#@ prototext: protoc
id: 1042  #@ uint64 = 1
customer: "Ada"  #@ string = 2
ship_to {  #@ Address = 3
 street: "12 Rue des Lilas"  #@ string = 1
 city: "Lyon"  #@ string = 2
 3: "69003"  #@ string
}
items {  #@ repeated Item = 4
 sku: "BK-101"  #@ string = 1
 quantity: 2  #@ uint32 = 2
}
items {  #@ repeated Item = 4
 sku: "PN-7"  #@ string = 1
 quantity: 1  #@ uint32 = 2
}
5: 1  #@ varint
```

protolens' `findings` lists the nodes another type fits better than the
one they are decoded as, here the nodes of the order no type was chosen
for, one JSON line each, then a summary:

```console
$ protolens --db old.db findings order.binpb
{"path":"3","at":[10,41],"kind":"mismatch","current_type":null,"current_score":null,"best_types":["shop.Address"],"best_score":-8,"tie_count":1,"collapsed":3,"range":"order.binpb@10..41"}
{"path":"4[0]","at":[43,53],"kind":"mismatch","current_type":null,"current_score":null,"best_types":["shop.Item"],"best_score":2,"tie_count":1,"collapsed":1,"range":"order.binpb@43..53"}
{"path":"4[1]","at":[55,63],"kind":"mismatch","current_type":null,"current_score":null,"best_types":["shop.Item"],"best_score":2,"tie_count":1,"collapsed":1,"range":"order.binpb@55..63"}
{"type":null,"swept":4,"collapsed":5,"findings":3,"omitted":null}
```

`export` prints one node, by its field numbers, as the server's `decode`
takes them:

```console
$ protolens --db shop.db export order.binpb --field 3
#@ prototext: protoc
street: "12 Rue des Lilas"  #@ string = 1
city: "Lyon"  #@ string = 2
postal_code: "69003"  #@ string = 3
```

protolens without a subcommand opens the same message in an interactive
interface: `protolens --db shop.db order.binpb`.

## Rebuild the .proto files

`-O` writes the `.proto` files themselves:

```console
$ protoback -I found -O proto
$ cat proto/shop/address.proto
// shop/address.proto

syntax = "proto3";

package shop;

message Address {
  string street = 1;
  string city = 2;
  string postal_code = 3;
}
```

And `protoback instantiate` writes an example message of each type
named, its values drawn from a seed, so that the same seed gives the
same message:

```console
$ protoback instantiate --db shop.db --rng-seed 7 -O samples shop.Order
samples/shop/Order.pb
$ prototext --db shop.db decode --type shop.Order --no-annotations samples/*
id: 538
customer: "s1212"
ship_to {
 street: "s6119"
 city: "s3234"
 postal_code: "s6009"
}
items {
 sku: "s4656"
 quantity: 472
}
status: STATUS_SHIPPED
```

Next: [the history of a schema](2-extract-settle-roots.md), from many
builds.
