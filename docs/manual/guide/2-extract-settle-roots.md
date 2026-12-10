<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 2. The history of a schema, from many builds

[Chapter 1](1-scan-build-decode.md) read one program. Here there are
three builds of it, and the question is how its schema changed: which
version came first, what each added, and which `.proto` files to build
from. git-seriate-fdp keeps the descriptors of each build as a
*snapshot* in a *store*, a git repository, then orders the snapshots
into one history.

The store is a bare git repository. Every command below runs in it, by
`git -C store.git`.

```console
$ git init -q --bare store.git
```

## Extract the builds

`extract` reads a program's descriptors and adds them as one snapshot.
`--id` names it, and `--build-time` says when the build was made, in
seconds since the epoch; without it, the file's modification time is
taken. `--split none` keeps one snapshot per program: by default, each
descriptor set a program holds is a snapshot of its own, named
`ID!set@START`.

They need not be extracted in order:

```console
$ git -C store.git seriate-fdp extract --split none --id v3 --build-time 1773100800 ../app-v3
added v3
$ git -C store.git seriate-fdp extract --split none --id v1 --build-time 1768003200 ../app-v1
added v1
$ git -C store.git seriate-fdp extract --split none --id v2 --build-time 1770681600 ../app-v2
added v2
$ git -C store.git seriate-fdp list
v1
v2
v3
```

## Order them into a history

`settle` sorts the snapshots: by build time first, then by what each
file's versions say of their order (a field added is newer than its
absence). It writes the result as the branch `main/default`, one commit
per snapshot, so that `git log` and `git diff` show the history. A dry
run first, then the real one:

```console
$ git -C store.git seriate-fdp settle --dry-run --into main
would settle main/default: kept 0, wrote 3 snapshot(s), replayed 0 commit(s)
$ git -C store.git seriate-fdp settle --into main
settled main/default: kept 0, wrote 3 snapshot(s), replayed 0 commit(s)
recorded in refs/seriate/histories/main
$ git -C store.git log --format=%s main/default
Snapshot v3
Snapshot v2
Snapshot v1
```

Each commit holds the snapshot's descriptors, rendered as text, so that
a diff between two snapshots is a diff of their schemas:

```console
$ git -C store.git diff --stat main/default~2 main/default
 shop/address.pb |  6 ++++++
 shop/order.pb   | 22 ++++++++++++++++++++++
 2 files changed, 28 insertions(+)
```

`score` gives the scores the sort maximizes, for the history's order or
for any order named: higher is better, and 0 is the best. `edge_score`
counts the comparisons the order contradicts. The settled order, then
one with v3 before v2:

```console
$ git -C store.git seriate-fdp score --into main
main/default snapshots=3 edge_score=0 interleaving_score=0 tau=0 comparisons=1 signals=1
$ git -C store.git seriate-fdp score v1 v3 v2
snapshots=3 edge_score=-1 interleaving_score=-1 tau=0 comparisons=1 signals=1
```

## Build from the history

`roots` writes the newest version of every file the history holds into
a directory, and prints the `-I` to give protoback:

```console
$ git -C store.git seriate-fdp roots --into main --out-dir ../roots
-I ../roots/default
$ protoback -I roots/default -O latest
$ ls latest/shop
address.proto
order.proto
```

## Lineages

When builds come from different branches of a product, their snapshots
belong in different *lineages*: each is settled as its own branch of
the history. A statement puts a snapshot in a lineage; `settle` then
moves it.

```console
$ git -C store.git seriate-fdp lineage set --dry-run beta v2
would move v2: default -> beta
$ git -C store.git seriate-fdp lineage set beta v2
moved v2: default -> beta
...
$ git -C store.git seriate-fdp lineage list
v2 beta
$ git -C store.git seriate-fdp settle --dry-run --into main
would move v2: main/default -> main/beta
would settle main/default: kept 1, wrote 1 snapshot(s), replayed 0 commit(s)
would settle main/beta: kept 0, wrote 1 snapshot(s), replayed 0 commit(s)
would save previous tips as refs/seriate/backups/main/1/*: default
$ git -C store.git seriate-fdp lineage unset v2
moved v2: beta -> default
...
```

A statement is recorded as a commit, which the elided line names.

## Look before changing

Every command that rewrites a history or deletes something has a dry
run, which writes nothing:

```console
$ git -C store.git seriate-fdp forget --dry-run --into main --reason "a test build" v2
would forget v2
would delete its snapshot v2
would rewrite main/default: kept 1, rewrote 1 snapshot(s), replayed 0 commit(s)
would save previous tips as refs/seriate/backups/main/1/*: default
would be kept by refs/seriate/forgotten/1
next: extract their replacements, if any, then settle, before sharing main
$ git -C store.git seriate-fdp prune --dry-run --all
would delete v1
would delete v2
would delete v3
3 of the 3 snapshot(s) to delete have a raw form their history doesn't hold: it would rebuild them as it holds them
$ git -C store.git seriate-fdp compact --dry-run --into main --cutoff 2026-03-01
would compact main/default: dropped 0, reduced 0, converted 0, marked 0
$ git -C store.git seriate-fdp migrate --dry-run
would move 0 snapshot(s) to refs/seriate/snapshots/
```

`prune` deletes snapshots from the store, not from the history, which
can rebuild each one as it holds it.

## What the store tells

`retention` says which snapshots keep the options marked
`retention = RETENTION_SOURCE`, which a build's descriptors usually
drop. None here: these files set no such option. The counts go to
standard error.

```console
$ git -C store.git seriate-fdp retention --states
v1	unknown	-	-	-	-	-	-
v2	unknown	-	-	-	-	-	-
v3	unknown	-	-	-	-	-	-
```

`advise` reads the history for what a build from it would get wrong
(two snapshots disagreeing on a file, a duplicate, a missing import),
and writes its advice: `fixups.yaml`, for a build to apply, and
`STATUS.md`, for a reader.

```console
$ git -C store.git seriate-fdp advise --into main --out-dir ../advice
$ ls advice
STATUS.md
fixups.yaml
$ git -C store.git seriate-fdp advise --into main --check --out-dir ../advice && echo current
fixups.yaml: up to date
STATUS.md: up to date
current
```

`hints` (experimental) reads what a program says of where its
descriptors come from: Go module paths, C++ generated files. The
fixture program, built by hand, says nothing:

```console
$ git -C store.git seriate-fdp hints ../app-v3
{"go":null,"cpp":null,"file":"../app-v3"}
```

Next: [the server](3-the-server.md), which answers the same questions
for an agent.
