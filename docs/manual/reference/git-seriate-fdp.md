# `git seriate-fdp`

Generated from the parser and the page's extras by its reference test (spec 0556 S7); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

```text
git seriate-fdp [OPTIONS] <COMMAND>
```

Store undated snapshots of files in git, and rebuild one linear history from them

## Options

- `-C, --chdir DIR`: Run as if started in this directory, as `git -C` does
- `-v, --verbose`: Say more on stderr; each command's help says what more
- `-q, --quiet`: Say less on stderr: no notes or warnings. Errors and deprecation lines are always printed

## `git seriate-fdp extract`

```text
git seriate-fdp extract [OPTIONS] [FILE]...
```

Add the descriptors each FILE embeds as a snapshot

### Options

- `--id ID`: The identity, for one file; its path by default
- `--build-time SECONDS`: Seconds since the epoch; the file's modification time by default
- `--order-hint N`: A revision number that grows with time, when the source has one: recorded and shown, not used to sort
- `--group NAME`: What to extract again to refresh this snapshot
- `--meta KEY=VALUE`: KEY=VALUE, shown, never interpreted; repeatable
- `--increasing-field-numbers`: Require fields in number order, as protoc writes them: for inputs known to come from protoc
- `--inflate`: Look into zip, gzip and zstd members, Java class files and Python modules too, nested up to 3 deep. Each descriptor found in one records its origin; changes what a snapshot holds, so a choice to make once for a history
- `--tar-out FILE`: Write the snapshots as an archive of a bare repository to FILE, or to standard output for -, instead of into a repository: none is needed (unpack with `mkdir r.git && tar xf FILE -C r.git`)
- `--split HOW`: `sets`: each framed set an input embeds is a snapshot of its own, `<input>!set@<start>`, the rest keeping the input's identity; `none`: each input whole (default `sets`; one of `sets`, `none`)
- `--as-one ID`: One snapshot of every file, named ID: the files are one build, such as a runfiles tree's modules
- `--from FILE`: The files to scan, one per line, from FILE, or standard input for -: for more than a command line holds
- `FILE`: The executables, libraries or other files to scan

## `git seriate-fdp hints`

```text
git seriate-fdp hints [OPTIONS] <FILE>...
```

Experimental: what each FILE tells about where its descriptors come from.

One JSON line per file, beyond what the descriptors say. Experimental: the format may change without notice in any release.

Go's `descriptor_vars`, `[package, suffix]` for each `<package>.fileDescriptor<suffix>` the file's symbol strings hold: `_` and 16 hex digits names the copy whose file name's SHA-256 begins with those 8 bytes, registered by that package; `_<name>_` and 16, a package and a stem, whose hash pairs nothing known; digits alone, a package only. Stripped builds have none.

### Options

- `FILE`: The executables to read; `-` reads one from standard input

## `git seriate-fdp retention`

```text
git seriate-fdp retention [OPTIONS]
```

Which snapshots keep source-only options, and which strip them.

Each snapshot of the store is `keeps` (a file sets an option marked `retention = RETENTION_SOURCE`), `strips` (none does, and a copy at the same path elsewhere, equal by elements, does, or a file shows the empty `features {}` protoc leaves) or `unknown`. Only `keeps` is stable: the others move as the store grows. Which options are source-only is read from every descriptor.proto the store holds, and ours. A summary of counts goes to standard error.

### Options

- `--keeps-as LINEAGE`: The `keeps` snapshots as `<identity> <LINEAGE>` lines, for `git seriate lineage set --from -`; only those in no lineage yet
- `--all`: With --keeps-as: every `keeps` snapshot, stated or not
- `--states`: Per snapshot, tab-separated, `-` for an empty field: identity, state, lineage, twins (copies elsewhere, the same file but for its source-only options, setting one), traces, the first evidence's path and option, and for a `keeps` snapshot its files lacking an option their twin keeps

## `git seriate-fdp advise`

```text
git seriate-fdp advise [OPTIONS]
```

What the history can't hold in one schema database, and which sources could fix it

### Options

- `--into HISTORY`: The history, or one of its lineages, H/L; the current one by default
- `--lineage NAME`: Over a history, a lineage to combine, repeatable, in order, the first holding a path winning it; `default` alone if none is given. Each lineage left out is said
- `-O, --out-dir DIR`: Write fixups.yaml and STATUS.md into DIR
- `--json`: The actions as JSON
- `--check`: Only check whether the generated files in --out-dir (or .) are current: exit 0 if they are, 1 if not, 2 for an error
- `--report-out FILE`: A protoback report (--report-out) of a build with the current fixups.yaml
- `--strict`: With --report-out: count as a problem what the build found and advise didn't foresee (a finding attached to no problem, an idle directive), listed under "Not foreseen:"

## `git seriate-fdp add`

```text
git seriate-fdp add [OPTIONS] <DIR>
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

## `git seriate-fdp settle`

```text
git seriate-fdp settle [OPTIONS] [ID]...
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

## `git seriate-fdp score`

```text
git seriate-fdp score [OPTIONS] [ID]...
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

## `git seriate-fdp compact`

```text
git seriate-fdp compact [OPTIONS] --cutoff <DATE>
```

Garbage-collect the history before a cutoff

### Options

- `--into HISTORY`: The history branch; the current one by default
- `--cutoff DATE`: Compact what was built before this date (YYYY-MM-DD, or seconds since the epoch)
- `--level N`: 1 (lossless): drop manual commits that change nothing, and second copies of a snapshot. 2: also drop snapshot commits that change nothing, their sources' records with them, and the commits whose every change is made again later. 3: also remove from snapshot commits the items changed again later (default `1`)
- `--dry-run`: List what would be dropped, and write nothing

## `git seriate-fdp list`

```text
git seriate-fdp list [OPTIONS]
```

List the snapshots

### Options

- `--record-only`: The record-only ones instead

## `git seriate-fdp forget`

```text
git seriate-fdp forget [OPTIONS] --reason <TEXT> <ID>...
```

Forget snapshots, out of the history and out of the store.

The history is rewritten from the oldest of them (every lineage's previous tip saved under refs/seriate/backups/); each snapshot is kept, with the reason, under refs/seriate/forgotten/.

### Options

- `--into HISTORY`: The history branch; the current one by default
- `--reason TEXT`: Why: kept with each forgotten snapshot
- `--dry-run`: Show what would be done, and write nothing
- `ID`: The snapshots' identities, or globs of them

## `git seriate-fdp prune`

```text
git seriate-fdp prune [OPTIONS]
```

Delete snapshots from the store.

Those matching --glob, or every one with --all, held by a history or not. A history rebuilds the snapshots it holds, without the raw forms it doesn't hold; those held by none are lost. --dry-run lists them first. (Formerly `drop`.)

### Options

- `--glob GLOB`: The snapshots matching this glob
- `--all`: Every snapshot of the store, held by a history or not
- `--record-only`: The record-only ones instead
- `--dry-run`: List what would be deleted, and delete nothing

## `git seriate-fdp import`

```text
git seriate-fdp import [OPTIONS] <DIR>...
```

Copy the snapshots of other repositories, of either layout

### Options

- `DIR`: The repositories to copy them from

## `git seriate-fdp accept`

```text
git seriate-fdp accept [OPTIONS] --reason <TEXT> [ID]...
```

Take snapshots whose meeting was undecided as the history's own.

Recorded, with the reason, under refs/seriate/accepted.

### Options

- `--reason TEXT`: Why: kept with each decision
- `--from FILE`: The decisions, as a refusal lists them, `<identity> <commit>` per line (- for standard input)
- `--dry-run`: Show what would be accepted, and write nothing
- `ID`: Identities of the store's undecided snapshots, or globs of them

## `git seriate-fdp lineage`

```text
git seriate-fdp lineage [OPTIONS] <COMMAND>
```

State which producer's lineage snapshots belong to.

After extracting them; `settle` sorts each lineage on its own.

### `git seriate-fdp lineage set`

```text
git seriate-fdp lineage set [OPTIONS] [NAME] [ID]...
```

Put snapshots in lineage NAME: `set NAME IDENTITY...`, or `set --from FILE`, one `<identity> <lineage>` per line (- for standard input)

#### Options

- `--from FILE`: The statements, one `<identity> <lineage>` per line
- `--dry-run`: Show what would change, and write nothing
- `NAME`: The lineage
- `ID`: The snapshots' identities

### `git seriate-fdp lineage unset`

```text
git seriate-fdp lineage unset [OPTIONS] <ID>...
```

Put snapshots back in the default lineage

#### Options

- `--dry-run`: Show what would change, and write nothing
- `ID`: The snapshots' identities

### `git seriate-fdp lineage list`

```text
git seriate-fdp lineage list [OPTIONS] [NAME]
```

The statements in force, `<identity> <lineage>`, those of lineage NAME only when given

#### Options

- `NAME`: Only this lineage's

## `git seriate-fdp roots`

```text
git seriate-fdp roots [OPTIONS]
```

Lay out the tips of a history's lineages for a builder, one root each.

In the order given, printing the `-I` options in that order: a path several lineages hold comes from the first.

### Options

- `--into HISTORY`: The history; the current branch's by default
- `--lineage NAME`: A lineage to combine, repeatable, in order; `default` alone if none is given. Each lineage left out is said
- `-O, --out-dir DIR`: A new or empty directory: DIR/<lineage>/ for each lineage named

## `git seriate-fdp migrate`

```text
git seriate-fdp migrate [OPTIONS] [HISTORY]
```

Move a repository of the former layout to the current one.

Its snapshot branches go under refs/seriate/snapshots/, then HISTORY, if given, to a history of lineages, HISTORY/default.

### Options

- `--into NEW`: Write the history as NEW/default instead, leaving HISTORY as it is: for a branch that can't be deleted (protected on a server)
- `--dry-run`: Show what would be moved, and write nothing
- `HISTORY`: A history in the former layout, a branch

## Exit status

- `0`: success, "nothing to add" included, and a closed standard output.
- `1`: a failure: not a repository, a store of the former layout, something refused; for `advise`, a problem left undecided; for `advise --check`, a stale fixups file.
- `2`: a usage error; for `advise`, any error.

## Environment

- `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL`: the committer of what a command writes, else `user.name` and `user.email`. A dry run needs none.
- `GIT_SERIATE_FDP_COMPLETE`: a shell's name (`bash`, `zsh`, `fish`): print that shell's completion script and exit.
- `GIT_SERIATE_FDP_GEN_MAN`: a directory: write the man pages there, one per command, and exit.

## Examples

### Extract the descriptors of three builds into a store

```sh
git seriate-fdp extract --id v1 --build-time 1768003200 builds/v1/app
git seriate-fdp extract --id v2 --build-time 1770681600 builds/v2/app
git seriate-fdp extract --id v3 --build-time 1773100800 builds/v3/app
```

### Order them, after a look

```sh
git seriate-fdp settle --dry-run --into main
git seriate-fdp settle --into main
```

### The directories protoc takes, for the newest of each file

```sh
git seriate-fdp roots --into main --out-dir roots/
```

### Which snapshots keep source-only options

```sh
git seriate-fdp retention --states
```

## See also

git-seriate(1), protoscan(1), protoback(1)
