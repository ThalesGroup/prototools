# `git seriate`

Generated from the parser and the page's extras by its reference test (spec 0556 S7); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

```text
git seriate [OPTIONS] <COMMAND>
```

Store undated snapshots of files in git, and rebuild one linear history from them

## Options

- `-C, --chdir DIR`: Run as if started in this directory, as `git -C` does
- `-v, --verbose`: Say more on stderr; each command's help says what more
- `-q, --quiet`: Say less on stderr: no notes or warnings. Errors and deprecation lines are always printed

## `git seriate add`

```text
git seriate add [OPTIONS] <DIR>
```

Add the files under DIR as a snapshot

### Options

- `--id ID`: Its identity, and so its ref, refs/seriate/snapshots/<ID>; DIR's name by default
- `--build-time SECONDS`: Seconds since the epoch; the newest file's modification time by default
- `--order-hint N`: A revision number that grows with time, when the source has one: recorded and shown, not used to sort
- `--group NAME`: What to extract again to refresh this snapshot
- `--meta KEY=VALUE`: KEY=VALUE, shown, never interpreted; repeatable
- `--builds FILE`: The snapshot's build info: a YAML file holding a builds map, as a snapshot's block records it (origin: record), copied from the extraction. None by default
- `--tar-out FILE`: Write the snapshot as an archive of a bare repository to FILE, or to standard output for -, instead of into a repository: none is needed (unpack with `mkdir r.git && tar xf FILE -C r.git`)
- `DIR`: The directory whose files, at any depth, are the snapshot

## `git seriate settle`

```text
git seriate settle [OPTIONS] [ID]...
```

Rebuild the recent history in sorted order

### Options

- `--into HISTORY`: The history branch; the current one by default
- `--cutoff DATE`: Re-sort from this date (YYYY-MM-DD, or seconds since the epoch); by default, the oldest new snapshot's less the settling window
- `--no-cutoff`: Re-sort the whole history
- `--settling-days DAYS`: The settling window, in days: by default, the cutoff is the oldest new snapshot's build time less this (default `60`)
- `--dry-run`: Show what would be done, and write nothing
- `--verify-canon`: Canonicalize every item, trusting no history commit, and report each one a commit claims canonical that isn't: exit 1 if any. With --dry-run, a check that writes nothing
- `--stats`: Print, on standard error, what each phase of the sort did, and every move of the greedy phases: which snapshot, from where to where (positions among the snapshots sorted, 0 the oldest)
- `--phase NAME`: Run this phase of the sort; repeat it to list the phases, in the order they run, each as often as listed: build-time, hints, containment, interleaving, highs, or none alone for none. The legacy order (build-time, containment, interleaving) by default; highs only when listed. highs is experimental: its name and its options may change (one of `build-time`, `hints`, `containment`, `interleaving`, `highs`, `none`)
- `--highs-limit SECONDS`: The highs phase: the exact search's time per component with a cycle, in seconds, after which the greedy rule decides it. 120. Experimental, as the phase
- `--highs-cap N`: The highs phase: the minimum sets enumerated per component, past which the greedy rule decides it. 64. Experimental, as the phase
- `--separate-producers DEFINITION`: The highs phase: no arrow between snapshots of different producers, the producer of a Go input read from its build info. main-major, the one to use: the main module path without a trailing /vN. For experiments: main, the main module path as recorded, which splits a project at each major version; path, the path line, which splits it at each command too. Off by default. Experimental, as the phase (one of `main`, `main-major`, `path`)
- `--highs-sources LIST`: The highs phase's sources of arrows, a comma list: containment (the files), deps (dominance over the dep lines of the build info), pins (dominance over the copies' pins). deps and pins need a front end that reads them (git seriate-fdp). containment by default. Experimental, as the phase
- `--highs-arrows-out FILE`: The highs phase: write every arrow it built, each lineage's under a line "# lineage NAME", one per line, tab-separated: from, to (identities, a block's joined by +), source (containment, dominance, hint), support, status (kept, redundant, dropped at stage 1 or 2), and contradicted or not; - for standard output. A contradiction marks two lines, one per source, where --stats counts it once per unit pair. Experimental, as the phase: the columns may change
- `--highs-verdicts-out FILE`: The highs phase: write the comparator's verdict on each file of each snapshot pair with files both ways, each lineage's under a line "# lineage NAME", one per line, tab-separated: the two identities in identity order (a, b), the file's path, and a-first, b-first or incomparable; - for standard output. Holds every comparison in memory until the phase ends, about 16 bytes each. Experimental, as the phase: the columns may change
- `--highs-verdicts-pairs FILE`: With --highs-verdicts-out: list the pairs a --highs-arrows-out file names instead, both ways or not, a block's members taken one by one; only theirs are held in memory. Experimental, as the phase
- `--start FILE`: Start the sort from this order instead of the identities' byte order: the identities, oldest first, one per line; blank lines and lines beginning with # ignored; - for standard input. It must name every snapshot being sorted
- `--order-out FILE`: Write the order the sort returned, in --start's format, each lineage's under a line "# lineage NAME"; - for standard output. With --dry-run too
- `--comparator NAME`: The comparator phase 3 directs pairs with, by name: the front end's default (text for git seriate; elements for git seriate-fdp), or another it offers (text)
- `--window DAYS|none`: Phase 3 compares two instances of a file only within this many days of each other's build time; none for every pair. 30 by default
- `ID`: The snapshots to settle; every new one by default

## `git seriate score`

```text
git seriate score [OPTIONS] [ID]...
```

Score an order with the sort's own code, writing nothing.

With no search: the snapshots named, in the order named, or each lineage's branch of a history (the current one by default) as it stands. One line per order: snapshots, edge_score, interleaving_score, tau, comparisons and signals, as key=value.

### Options

- `--into HISTORY`: Each lineage's branch of this history
- `--lineage NAME`: This lineage's branch alone
- `--from FILE`: The snapshots' identities, oldest first, one per line; blank lines and lines beginning with # ignored; - for standard input
- `ID`: The snapshots' identities, oldest first
- `--comparator NAME`: The comparator phase 3 directs pairs with, by name: the front end's default (text for git seriate; elements for git seriate-fdp), or another it offers (text)
- `--window DAYS|none`: Phase 3 compares two instances of a file only within this many days of each other's build time; none for every pair. 30 by default

## `git seriate compact`

```text
git seriate compact [OPTIONS] --cutoff <DATE>
```

Garbage-collect the history before a cutoff

### Options

- `--into HISTORY`: The history branch; the current one by default
- `--cutoff DATE`: Compact what was built before this date (YYYY-MM-DD, or seconds since the epoch)
- `--level N`: 1 (lossless): drop manual commits that change nothing, and second copies of a snapshot. 2: also drop snapshot commits that change nothing, their sources' records with them, and the commits whose every change is made again later. 3: also remove from snapshot commits the items changed again later (default `1`)
- `--dry-run`: List what would be dropped, and write nothing

## `git seriate list`

```text
git seriate list [OPTIONS]
```

List the snapshots

### Options

- `--record-only`: The record-only ones instead

## `git seriate forget`

```text
git seriate forget [OPTIONS] --reason <TEXT> <ID>...
```

Forget snapshots, out of the history and out of the store.

The history is rewritten from the oldest of them (every lineage's previous tip saved under refs/seriate/backups/); each snapshot is kept, with the reason, under refs/seriate/forgotten/.

### Options

- `--into HISTORY`: The history branch; the current one by default
- `--reason TEXT`: Why: kept with each forgotten snapshot
- `--dry-run`: Show what would be done, and write nothing
- `ID`: The snapshots' identities, or globs of them

## `git seriate prune`

```text
git seriate prune [OPTIONS]
```

Delete snapshots from the store.

Those matching --glob, or every one with --all, held by a history or not. A history rebuilds the snapshots it holds, without the raw forms it doesn't hold; those held by none are lost. --dry-run lists them first. (Formerly `drop`.)

### Options

- `--glob GLOB`: The snapshots matching this glob
- `--all`: Every snapshot of the store, held by a history or not
- `--record-only`: The record-only ones instead
- `--dry-run`: List what would be deleted, and delete nothing

## `git seriate import`

```text
git seriate import [OPTIONS] <DIR>...
```

Copy the snapshots of other repositories, of either layout

### Options

- `DIR`: The repositories to copy them from

## `git seriate accept`

```text
git seriate accept [OPTIONS] --reason <TEXT> [ID]...
```

Take snapshots whose meeting was undecided as the history's own.

Recorded, with the reason, under refs/seriate/accepted.

### Options

- `--reason TEXT`: Why: kept with each decision
- `--from FILE`: The decisions, as a refusal lists them, `<identity> <commit>` per line (- for standard input)
- `--dry-run`: Show what would be accepted, and write nothing
- `ID`: Identities of the store's undecided snapshots, or globs of them

## `git seriate lineage`

```text
git seriate lineage [OPTIONS] <COMMAND>
```

State which producer's lineage snapshots belong to.

After extracting them; `settle` sorts each lineage on its own.

### `git seriate lineage set`

```text
git seriate lineage set [OPTIONS] [NAME] [ID]...
```

Put snapshots in lineage NAME: `set NAME IDENTITY...`, or `set --from FILE`, one `<identity> <lineage>` per line (- for standard input)

#### Options

- `--from FILE`: The statements, one `<identity> <lineage>` per line
- `--dry-run`: Show what would change, and write nothing
- `NAME`: The lineage
- `ID`: The snapshots' identities

### `git seriate lineage unset`

```text
git seriate lineage unset [OPTIONS] <ID>...
```

Put snapshots back in the default lineage

#### Options

- `--dry-run`: Show what would change, and write nothing
- `ID`: The snapshots' identities

### `git seriate lineage list`

```text
git seriate lineage list [OPTIONS] [NAME]
```

The statements in force, `<identity> <lineage>`, those of lineage NAME only when given

#### Options

- `NAME`: Only this lineage's

## `git seriate roots`

```text
git seriate roots [OPTIONS]
```

Lay out the tips of a history's lineages for a builder, one root each.

In the order given, printing the `-I` options in that order: a path several lineages hold comes from the first.

### Options

- `--into HISTORY`: The history; the current branch's by default
- `--lineage NAME`: A lineage to combine, repeatable, in order; `default` alone if none is given. Each lineage left out is said
- `-O, --out-dir DIR`: A new or empty directory: DIR/<lineage>/ for each lineage named

## `git seriate migrate`

```text
git seriate migrate [OPTIONS] [HISTORY]
```

Move a repository of the former layout to the current one.

Its snapshot branches go under refs/seriate/snapshots/, then HISTORY, if given, to a history of lineages, HISTORY/default.

### Options

- `--into NEW`: Write the history as NEW/default instead, leaving HISTORY as it is: for a branch that can't be deleted (protected on a server)
- `--dry-run`: Show what would be moved, and write nothing
- `HISTORY`: A history in the former layout, a branch

## Exit status

- `0`: success, "nothing to add" included, and a closed standard output.
- `1`: a failure: not a repository, a store of the former layout, something refused; for `settle --verify-canon`, an item a history commit claims canonical that isn't.
- `2`: a usage error.

## Environment

- `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL`: the committer of what a command writes, else `user.name` and `user.email`. A dry run needs none.
- `GIT_SERIATE_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print that shell's completion script and exit.
- `GIT_SERIATE_GEN_MAN`: a directory: write the man pages there, one per command, and exit.

## Examples

### Add three snapshots, then order them

```sh
git seriate add --id v1 --build-time 1768003200 snapshots/v1
git seriate add --id v2 --build-time 1770681600 snapshots/v2
git seriate add --id v3 --build-time 1773100800 snapshots/v3
git seriate settle --dry-run --into main
git seriate settle --into main
```

### Score the order a history holds

```sh
git seriate score --into main
```

### Delete the snapshots a history holds, after a look

```sh
git seriate prune --dry-run --all
git seriate prune --all
```

## See also

git-seriate-fdp(1), git(1)
