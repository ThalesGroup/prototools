<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 3. The server: the same questions, for an agent

prototools-mcp answers the questions of chapters 1 and 2 for a model, as
tool calls of the Model Context Protocol (MCP). An MCP client starts it
and speaks to it over standard input and output; the
[agents' chapter](../agents.md) says how a model should use it, and this
chapter shows its answers.

Here, first, the database of chapter 1 and the store of chapter 2, made
again:

```console
$ protoscan --out-dir found --origins-out found.tsv app-v3
$ protoback -I found --db-out shop.db
$ protoscan --out-dir old --origins-out old.tsv app-v1
$ protoback -I old --db-out old.db
$ git init -q --bare store.git
$ git -C store.git seriate-fdp extract --split none --id v1 --build-time 1768003200 ../app-v1
added v1
$ git -C store.git seriate-fdp extract --split none --id v2 --build-time 1770681600 ../app-v2
added v2
$ git -C store.git seriate-fdp settle --into main
settled main/default: kept 0, wrote 2 snapshot(s), replayed 0 commit(s)
recorded in refs/seriate/histories/main
$ git -C store.git seriate-fdp extract --split none --id v3 --build-time 1773100800 ../app-v3
added v3
```

Below, a block starts the server with its command line, then shows each
call, `> TOOL ARGUMENTS`, and the result the server returns, as JSON.

## Its guide, for the model

The server carries the guide a model needs, at its own version: the
[agents' chapter](../agents.md), the [recipes](../recipes.md), the
[concepts](../concepts.md) and the [glossary](../glossary.md). `guide`
lists them with their sections, and returns one, or one section:

```mcp
$ prototools-mcp --root .
> guide {}
{
...
  "pages": [
    {
      "page": "agents",
      "source": "server",
      "title": "For agents",
      "sections": [
        {
          "section": "which-tool-for-which-question",
          "title": "Which tool for which question",
          "level": 2
        },
...
  ],
  "read": "guide with `page` (and `section`) returns its text; a link written guide:PAGE#SECTION may be passed as `page`"
}
> guide {"page": "agents", "section": "three-outcomes"}
{
  "page": "agents",
...
  "truncated": false,
  "section": "three-outcomes"
}
```

The same pages are offered as MCP resources, `prototools-mcp://guide/NAME`,
for a client that lets its user attach them. The server's instructions,
which a client reads when it connects, start by pointing at `guide`.

## A database, and paths under a root

The operator names a database, and the directories a call may read:
every path a call gives is under a `--root`, relative to the first. A
call answers with the database it used.

```mcp
$ prototools-mcp --root . --db shop.db
> scan {"path": "app-v3"}
{
  "source": "app-v3",
  "len": 622,
  "found": 2,
  "descriptors": [
    {
      "name": "shop/address.proto",
      "place": "app-v3@90..212"
    },
    {
      "name": "shop/order.proto",
      "place": "app-v3@215..558"
    }
  ]
}
> guess_type {"blob": {"path": "order.binpb"}, "top": 2}
{
  "verdict": "clear",
  "margin": null,
  "tied": 1,
  "candidates": [
    {
      "type": "shop.Order",
      "score": 13,
      "matched": 13,
      "unknown": 0,
      "out_of_range": 0,
      "non_canonical": 0,
      "mismatches": 0,
      "truncated": 0,
      "packing": 0
    }
  ],
  "omitted": 0,
  "vetoed": 2,
  "database": {
    "path": "./shop.db",
    "files": 2,
    "types": 4,
    "graph": true
  },
  "blob": {
    "source": "order.binpb",
    "len": 65,
    "range": "./order.binpb@0..65"
  }
}
> decode {"blob": {"path": "order.binpb"}, "max_fields": 3}
{
  "database": {
    "path": "./shop.db",
    "files": 2,
    "types": 4,
    "graph": true
  },
  "type": "shop.Order",
  "blob": {
    "source": "order.binpb",
    "len": 65,
    "range": "./order.binpb@0..65"
  },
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
      "payload": "./order.binpb@10..41"
    }
  ],
  "truncated": true,
  "verdict": "clear",
...
  "remaining": 10
}
> show_type {"type": "Address"}
{
  "type": "shop.Address",
  "kind": "message",
  "file": "shop/address.proto",
  "package": "shop",
  "fields": [
    {
      "number": 1,
      "name": "street",
      "label": "optional",
      "type": "string"
    },
    {
      "number": 2,
      "name": "city",
      "label": "optional",
      "type": "string"
    },
    {
      "number": 3,
      "name": "postal_code",
      "label": "optional",
      "type": "string"
    }
  ],
  "nested": [],
  "extensions": [],
  "references": [],
  "database": {
    "path": "./shop.db",
    "files": 2,
    "types": 4,
    "graph": true
  }
}
> score_type {"blob": {"path": "order.binpb"}, "type": "shop.Order"}
{
  "database": {
    "path": "./shop.db",
    "files": 2,
    "types": 4,
    "graph": true
  },
  "type": "shop.Order",
  "blob": {
    "source": "order.binpb",
    "len": 65,
    "range": "./order.binpb@0..65"
  },
  "vetoed": false,
  "score": 13,
  "matched": 13,
  "unknown": 0,
  "out_of_range": 0,
  "non_canonical": 0,
  "mismatches": 0,
  "truncated": 0,
  "packing": 0
}
> is_canonical {"blob": {"path": "order.binpb"}}
{
  "database": {
    "path": "./shop.db",
    "files": 2,
    "types": 4,
    "graph": true
  },
  "type": "shop.Order",
  "blob": {
    "source": "order.binpb",
    "len": 65,
    "range": "./order.binpb@0..65"
  },
  "canonical": true,
  "anomalies": []
}
> hints {"paths": ["app-v3"]}
{
  "files": [
    {
      "go": null,
      "cpp": null,
      "file": "app-v3"
    }
  ]
}
```

A place `scan` gives is a blob for the other tools, here decoded as the
descriptor it is. A file outside the root is refused, though it exists:

```console
$ printf x > ../outside.bin
```

```mcp
$ prototools-mcp --root . --db shop.db
> decode {"blob": {"path": "app-v3@90..212"}, "type": "google.protobuf.FileDescriptorProto", "max_depth": 0}
{
  "database": {
    "path": "./shop.db",
    "files": 2,
    "types": 4,
    "graph": true
  },
  "type": "google.protobuf.FileDescriptorProto",
  "blob": {
    "source": "app-v3@90..212",
    "len": 122,
    "range": "./app-v3@90..212"
  },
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
      "payload": "./app-v3@118..204"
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
> guess_type {"blob": {"path": "../outside.bin"}}
error: guess_type: ../outside.bin is outside the server's roots (.)
```

## A catalog of databases

With many databases, the operator gives them names in a catalog, a TOML
file, and the model chooses among them. With a catalog and no `--db`, a
call must name its database, or `use_db` choose one for the session:

```console
$ printf '[db.newest]\npath = "shop.db"\ndescription = "the newest build"\n[db.first]\npath = "old.db"\ndescription = "the first build"\n' > catalog.toml
```

```mcp
$ prototools-mcp --root . --catalog catalog.toml
> decode {"blob": {"path": "order.binpb"}}
error: decode: no database chosen: pass `db`, or call use_db with one of the catalog's entries (catalog.toml):
  first: available (the first build)
  newest: available (the newest build)
> use_db {"db": "first"}
{
  "database": {
    "path": "./old.db",
    "files": 2,
    "types": 3,
    "graph": true,
    "catalog_name": "first"
  },
  "replaced": {
    "db": null,
    "source": "none"
  }
}
> findings {"blob": {"path": "order.binpb"}, "type": "shop.Order"}
{
  "database": {
    "path": "./old.db",
    "files": 2,
    "types": 3,
    "graph": true,
    "catalog_name": "first"
  },
  "type": "shop.Order",
  "blob": {
    "source": "order.binpb",
    "len": 65,
    "range": "./order.binpb@0..65"
  },
  "swept": 9,
  "findings": []
}
> about {}
{
...
  "roots": [
    {
      "path": ".",
      "source": "--root"
    }
  ],
  "catalog": {
    "file": "catalog.toml",
    "entries": [
      {
        "name": "first",
        "path": "old.db",
        "absolute": "./old.db",
        "description": "the first build",
        "status": "available",
        "graph": true,
        "index": true
      },
      {
        "name": "newest",
        "path": "shop.db",
        "absolute": "./shop.db",
        "description": "the newest build",
        "status": "available",
        "graph": true,
        "index": true
      }
    ]
  },
  "default": {
    "db": "first",
    "source": "use_db"
  },
  "loaded": [
    "./old.db"
  ],
  "stores": false,
  "deadline": 10,
  "long_deadline": 300,
  "guide_dirs": []
}
```

The first call fails, listing the catalog. `findings`, given the type
the old schema can't guess, sweeps the message and finds nothing: what
the old schema lacks are fields it doesn't know (`decode` shows them by
number), not nodes another type fits better.

## A store, read and previewed

With `--stores`, the server offers 14 more tools on a store under its
roots. Those that read answer as the commands of chapter 2 do; the
others preview a command as its dry run: the server never writes.

```mcp
$ prototools-mcp --root . --stores
> store_list {"store": "store.git"}
{
  "record_only": false,
  "snapshots": [
    "v1",
    "v2",
    "v3"
  ]
}
> store_score {"store": "store.git", "into": "main"}
{
  "comparator": "elements",
  "scored": [
    {
      "branch": "main/default",
      "snapshots": 2,
      "edge_score": 0,
      "interleaving_score": 0,
      "tau": 0,
      "comparisons": 0,
      "version_pairs": 0,
      "signals": 0,
      "unreadable": 0,
      "warnings": []
    }
  ]
}
> store_roots {"store": "store.git", "into": "main"}
{
  "history": "main",
  "lineages": [
    "default"
  ],
  "left_out": []
}
> store_settle {"store": "store.git", "into": "main"}
{
  "dry_run": true,
  "history": "main",
  "lineages": [
    {
      "branch": "main/default",
      "kept": 2,
      "written": [
        "v3"
      ],
      "replayed": [],
      "backup": "refs/seriate/backups/main/1/default",
      "order": [
        "v1",
        "v2",
        "v3"
      ],
      "notes": [],
      "warnings": []
    }
  ],
  "moved": [],
  "emptied": [],
  "saved": {
    "set": "refs/seriate/backups/main/1",
    "lineages": [
      "default"
    ]
  },
  "not_canonical": [],
  "notes": [],
  "lines": [
    "would settle main/default: kept 2, wrote 1 snapshot(s), replayed 0 commit(s)",
    "would save previous tips as refs/seriate/backups/main/1/*: default"
  ]
}
> store_lineage_set {"store": "store.git", "lineage": "beta", "identities": ["v2"]}
{
  "dry_run": true,
  "changed": [
    {
      "identity": "v2",
      "from": "default",
      "to": "beta"
    }
  ],
  "unchanged": [],
  "lines": [
    "would move v2: default -> beta"
  ]
}
> store_lineage_list {"store": "store.git"}
{
  "statements": []
}
> store_lineage_unset {"store": "store.git", "identities": ["v1"]}
{
  "dry_run": true,
  "changed": [],
  "unchanged": [
    "v1"
  ],
  "lines": [
    "unchanged v1",
    "nothing to record"
  ]
}
> store_forget {"store": "store.git", "into": "main", "identities": ["v2"], "reason": "a test build"}
{
  "dry_run": true,
  "history": "main",
  "forgotten": [
    "v2"
  ],
  "deleted": [
    "v2"
  ],
  "emptied": [],
  "record": "refs/seriate/forgotten/1",
  "saved": {
    "set": "refs/seriate/backups/main/1",
    "lineages": [
      "default"
    ]
  },
  "lines": [
    "would forget v2",
    "would delete its snapshot v2",
    "would rewrite main/default: kept 1, rewrote 0 snapshot(s), replayed 0 commit(s)",
    "would save previous tips as refs/seriate/backups/main/1/*: default",
    "would be kept by refs/seriate/forgotten/1",
    "next: extract their replacements, if any, then settle, before sharing main"
  ]
}
> store_prune {"store": "store.git", "glob": "v3"}
{
  "dry_run": true,
  "deleted": [
    {
      "identity": "v3",
      "held": false
    }
  ],
  "raw_forms_lost": 0,
  "held_by_none": 1,
  "lines": [
    "would delete v3, held by no history",
    "1 of the 1 snapshot(s) are held by no history and cannot be rebuilt"
  ]
}
> store_compact {"store": "store.git", "into": "main", "cutoff": "2026-03-01"}
{
  "dry_run": true,
  "lineages": [
    {
      "branch": "main/default",
      "dropped": 0,
      "reduced": 0,
      "converted": 0,
      "marked": 0,
      "snapshots_deleted": [],
      "warnings": []
    }
  ],
  "saved": null,
  "lines": [
    "would compact main/default: dropped 0, reduced 0, converted 0, marked 0"
  ]
}
> store_accept {"store": "store.git", "identities": ["v3"], "reason": "checked by hand"}
error: store_accept: no undecided snapshot matches "v3": nothing accepted
> store_migrate {"store": "store.git"}
{
  "dry_run": true,
  "snapshots_moved": [],
  "history": null
}
> store_retention {"store": "store.git"}
{
  "summary": "retention: 3 snapshots: 0 keep, 0 strip, 3 unknown\nstrips: 0 on twins (0 on one only), 0 on traces alone\nkeeps with a lacking twin: 0\nlineages holding both keeps and strips: 0\nkeeps skipped as already stated: 0\nsource-only marks in disagreement between copies: 0\nfiles a looser key would twin (custom options' values dropped): 0",
  "disagreements": 0,
  "loose_only": 0,
  "verdicts": [
    {
      "identity": "v1",
      "state": "unknown",
      "lineage": null,
      "twins": 0,
      "traces": 0,
      "evidence": null,
      "lacking": 0
    },
    {
      "identity": "v2",
      "state": "unknown",
      "lineage": null,
      "twins": 0,
      "traces": 0,
      "evidence": null,
      "lacking": 0
    },
    {
      "identity": "v3",
      "state": "unknown",
      "lineage": null,
      "twins": 0,
      "traces": 0,
      "evidence": null,
      "lacking": 0
    }
  ]
}
> store_advise {"store": "store.git", "into": "main"}
{
  "undecided": false,
  "advice": {
    "candidates": [],
    "no_source": []
  }
}
```

`store_settle` shows that v3, extracted after the history was settled,
would be written on top of it. `store_accept` fails: no snapshot is
waiting for a decision.
