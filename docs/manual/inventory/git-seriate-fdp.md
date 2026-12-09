# `git seriate-fdp`: the command line

Generated from the parser by its inventory test (spec 0552 S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.

## `git seriate-fdp`

Store undated snapshots of files in git, and rebuild one linear history from them

Help: `-h` 28 lines, `--help` 35 lines; spec numbers in `--help`: 4.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `directory` | `-C` |  | `DIR` |  |  |  | global | Run as if started in this directory |
| `verbose` | `--verbose` |  |  | `false` |  |  | global | Say more: each snapshot whose labels differ, not only each key |

## `git seriate-fdp extract`

Add the descriptors each FILE embeds as a snapshot

Help: `-h` 22 lines, `--help` 53 lines; spec numbers in `--help`: 4.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `id` | `--id` |  | `ID` |  |  |  |  | The identity, for one file; its path by default |
| `build_time` | `--build-time` |  | `BUILD_TIME` |  |  |  |  | Seconds since the epoch; the file's modification time by default |
| `order_hint` | `--order-hint` |  | `ORDER_HINT` |  |  |  |  | A revision number that grows with time, when the source has one: recorded and shown, not used to sort |
| `group` | `--group` |  | `GROUP` |  |  |  |  | What to extract again to refresh this snapshot |
| `metadata` | `--meta` |  | `KEY=VALUE` |  |  |  | repeatable | KEY=VALUE, shown, never interpreted; repeatable |
| `increasing_field_numbers` | `--increasing-field-numbers` |  |  | `false` |  |  |  | Require fields in number order, as protoc writes them (spec 0449): for inputs known to come from protoc |
| `inflate` | `--inflate` |  |  | `false` |  |  |  | Look into zip and gzip members too, nested up to 3 deep (spec 0480). Each descriptor found in one records its origin; changes what a snapshot holds, so a choice to make once for a history |
| `tar_out` | `--tar-out` |  | `FILE` |  |  |  |  | Write the snapshots as an archive of a bare repository to FILE, or to standard output for -, instead of into a repository: none is needed (unpack with `mkdir r.git && tar xf FILE -C r.git`) |
| `split` | `--split` |  | `HOW` | `sets` | `sets`, `none` |  |  | `sets`: each framed set an input embeds is a snapshot of its own, `<input>!set@<start>`, the rest keeping the input's identity; `none`: each input whole (spec 0495 S2) |
| `as_one` | `--as-one` |  | `ID` |  |  |  |  | One snapshot of every file, named ID: the files are one build, such as a runfiles tree's modules (spec 0495 S3) |
| `files_from` | `--files-from` |  | `FILE` |  |  |  |  | The files to scan, one per line, from FILE, or standard input for -: for more than a command line holds |
| `files` | `position 1` |  | `FILES` |  |  |  | repeatable, several | The executables, libraries or other files to scan |

## `git seriate-fdp hints`

Experimental: what each FILE tells about where its descriptors come from

Help: `-h` 11 lines, `--help` 21 lines; spec numbers in `--help`: 2.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `files` | `position 1` |  | `FILES` |  |  |  | required, repeatable, several | The executables to read |

## `git seriate-fdp retention`

Which snapshots keep source-only options, and which strip them

Help: `-h` 11 lines, `--help` 24 lines; spec numbers in `--help`: 1.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `keeps_as` | `--keeps-as` |  | `LINEAGE` |  |  |  |  | The `keeps` snapshots as `<identity> <LINEAGE>` lines, for `git seriate lineage set --from -`; only those in no lineage yet |
| `all` | `--all` |  |  | `false` |  |  |  | With --keeps-as: every `keeps` snapshot, stated or not |
| `states` | `--states` |  |  | `false` |  |  |  | Per snapshot, tab-separated, `-` for an empty field: identity, state, lineage, twins (copies elsewhere, the same file but for its source-only options, setting one), traces, the first evidence's path and option, and for a `keeps` snapshot its files lacking an option their twin keeps |

## `git seriate-fdp advise`

What the history can't hold in one schema database, and which sources could fix it

Help: `-h` 15 lines, `--help` 34 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `into` | `--into` |  | `INTO` |  |  |  |  | The history, or one of its lineages, H/L; the current one by default |
| `lineages` | `--lineage` |  | `NAME` |  |  |  | repeatable | Over a history, a lineage to combine, repeatable, in order, the first holding a path winning it; `default` alone if none is given. Each lineage left out is said |
| `out` | `--out` |  | `DIR` |  |  |  |  | Write fixups.yaml and STATUS.md into DIR |
| `json` | `--json` |  |  | `false` |  |  |  | The actions as JSON |
| `check` | `--check` |  |  | `false` |  |  |  | Only check whether the generated files in --out (or .) are current |
| `report` | `--report` |  | `FILE` |  |  |  |  | A protoback report of a build with the current fixups.yaml |
| `strict` | `--strict` |  |  | `false` |  |  |  | With --report: exit 1 if the build found what advise didn't foresee (a finding attached to no problem, an idle directive), listed under "Not foreseen:" |

## `git seriate-fdp add`

Add the files under DIR as a snapshot

Help: `-h` 18 lines, `--help` 38 lines; spec numbers in `--help`: 1.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `id` | `--id` |  | `ID` |  |  |  |  | Its identity, and so its ref, refs/seriate/snapshots/<ID>; DIR's name by default |
| `build_time` | `--build-time` |  | `BUILD_TIME` |  |  |  |  | Seconds since the epoch; the newest file's modification time by default |
| `order_hint` | `--order-hint` |  | `ORDER_HINT` |  |  |  |  | A revision number that grows with time, when the source has one: recorded and shown, not used to sort |
| `group` | `--group` |  | `GROUP` |  |  |  |  | What to extract again to refresh this snapshot |
| `metadata` | `--meta` |  | `KEY=VALUE` |  |  |  | repeatable | KEY=VALUE, shown, never interpreted; repeatable |
| `builds` | `--builds` |  | `FILE` |  |  |  |  | The snapshot's build info: a YAML file holding a builds map, as a snapshot's block records it (origin: record), copied from the extraction (spec 0516 S11). None by default |
| `tar_out` | `--tar-out` |  | `FILE` |  |  |  |  | Write the snapshot as an archive of a bare repository to FILE, or to standard output for -, instead of into a repository: none is needed (unpack with `mkdir r.git && tar xf FILE -C r.git`) |
| `dir` | `position 1` |  | `DIR` |  |  |  | required | The directory whose files, at any depth, are the snapshot |

## `git seriate-fdp settle`

Rebuild the recent history in sorted order

Help: `-h` 52 lines, `--help` 78 lines; spec numbers in `--help`: 6.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `into` | `--into` |  | `INTO` |  |  |  |  | The history branch; the current one by default |
| `cutoff` | `--cutoff` |  | `CUTOFF` |  |  |  |  | Re-sort from this date (YYYY-MM-DD, or seconds since the epoch); by default, the oldest new snapshot's less the settling window |
| `no_cutoff` | `--no-cutoff` |  |  | `false` |  |  |  | Re-sort the whole history |
| `settling_days` | `--settling-days` |  | `SETTLING_DAYS` | `60` |  |  |  |  |
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | Show what would be done, and write nothing |
| `verify_canon` | `--verify-canon` |  |  | `false` |  |  |  | Canonicalize every item, trusting no history commit, and report each one a commit claims canonical that isn't: exit 1 if any. With --dry-run, a check that writes nothing |
| `stats` | `--stats` |  |  | `false` |  |  |  | Print, on standard error, what each phase of the sort did, and every move of the greedy phases: which snapshot, from where to where (positions among the snapshots sorted, 0 the oldest) |
| `phases` | `--phase` |  | `NAME` |  | `build-time`, `hints`, `containment`, `interleaving`, `highs`, `none` |  | repeatable | Run this phase of the sort; repeat it to list the phases, in the order they run, each as often as listed: build-time, hints, containment, interleaving, highs, or none alone for none. The legacy order (build-time, containment, interleaving) by default; highs (spec 0516) only when listed. highs is experimental: its name and its options may change |
| `highs_limit` | `--highs-limit` |  | `SECONDS` |  |  |  |  | The highs phase: the exact search's time per component with a cycle, in seconds, after which the greedy rule decides it. 120. Experimental, as the phase |
| `highs_cap` | `--highs-cap` |  | `N` |  |  |  |  | The highs phase: the minimum sets enumerated per component, past which the greedy rule decides it. 64. Experimental, as the phase |
| `separate_producers` | `--separate-producers` |  | `DEFINITION` |  | `main`, `main-major`, `path` |  |  | The highs phase: no arrow between snapshots of different producers, the producer of a Go input read from its build info. main-major, the one to use: the main module path without a trailing /vN. For experiments: main, the main module path as recorded, which splits a project at each major version; path, the path line, which splits it at each command too. Off by default. Experimental, as the phase |
| `highs_sources` | `--highs-sources` |  | `LIST` |  |  |  |  | The highs phase's sources of arrows, a comma list (spec 0517): containment (the files), deps (dominance over the dep lines of the build info), pins (dominance over the copies' pins). deps and pins need a front end that reads them (git seriate-fdp). containment by default. Experimental, as the phase |
| `highs_arrows_out` | `--highs-arrows-out` |  | `FILE` |  |  |  |  | The highs phase: write every arrow it built, each lineage's under a line "# lineage NAME", one per line, tab-separated: from, to (identities, a block's joined by +), source (containment, dominance, hint), support, status (kept, redundant, dropped at stage 1 or 2), and contradicted or not; - for standard output (spec 0517 S14). A contradiction marks two lines, one per source, where --stats counts it once per unit pair (S17). Experimental, as the phase: the columns may change |
| `highs_verdicts_out` | `--highs-verdicts-out` |  | `FILE` |  |  |  |  | The highs phase: write the comparator's verdict on each file of each snapshot pair with files both ways, each lineage's under a line "# lineage NAME", one per line, tab-separated: the two identities in identity order (a, b), the file's path, and a-first, b-first or incomparable; - for standard output. Holds every comparison in memory until the phase ends, about 16 bytes each (spec 0518). Experimental, as the phase: the columns may change |
| `highs_verdicts_pairs` | `--highs-verdicts-pairs` |  | `FILE` |  |  |  |  | With --highs-verdicts-out: list the pairs a --highs-arrows-out file names instead, both ways or not, a block's members taken one by one; only theirs are held in memory (spec 0518 S4). Experimental, as the phase |
| `start` | `--start` |  | `FILE` |  |  |  |  | Start the sort from this order instead of the identities' byte order: the identities, oldest first, one per line; blank lines and lines beginning with # ignored. It must name every snapshot being sorted |
| `order_out` | `--order-out` |  | `FILE` |  |  |  |  | Write the order the sort returned, in --start's format, each lineage's under a line "# lineage NAME"; - for standard output. With --dry-run too |
| `comparator` | `--comparator` |  | `NAME` |  |  |  |  | The comparator phase 3 directs pairs with, by name: the front end's default (text for git seriate; elements for git seriate-fdp, spec 0513), or another it offers (text) |
| `window` | `--window` |  | `DAYS\|none` |  |  |  |  | Phase 3 compares two instances of a file only within this many days of each other's build time; none for every pair. 30 by default |
| `branches` | `position 1` |  | `BRANCHES` |  |  |  | repeatable, several | The snapshots to settle; every new one by default |

## `git seriate-fdp score`

Score an order with the sort's own code, with no search, and write nothing: the snapshots named, in the order named, or each lineage's branch of a history (the current one by default) as it stands. One line per order: snapshots, edge_score, interleaving_score, tau, comparisons and signals, as key=value

Help: `-h` 16 lines, `--help` 32 lines; spec numbers in `--help`: 1.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `into` | `--into` |  | `INTO` |  |  |  |  | Each lineage's branch of this history |
| `lineage` | `--lineage` |  | `LINEAGE` |  |  |  |  | This lineage's branch alone |
| `from` | `--from` |  | `FILE` |  |  |  |  | The snapshots' identities, oldest first, one per line; blank lines and lines beginning with # ignored |
| `identities` | `position 1` |  | `IDENTITIES` |  |  |  | repeatable, several | The snapshots' identities, oldest first |
| `comparator` | `--comparator` |  | `NAME` |  |  |  |  | The comparator phase 3 directs pairs with, by name: the front end's default (text for git seriate; elements for git seriate-fdp, spec 0513), or another it offers (text) |
| `window` | `--window` |  | `DAYS\|none` |  |  |  |  | Phase 3 compares two instances of a file only within this many days of each other's build time; none for every pair. 30 by default |

## `git seriate-fdp compact`

Garbage-collect the history before a cutoff

Help: `-h` 12 lines, `--help` 27 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `into` | `--into` |  | `INTO` |  |  |  |  | The history branch; the current one by default |
| `cutoff` | `--cutoff` |  | `CUTOFF` |  |  |  | required | Compact what was built before this date (YYYY-MM-DD, or seconds since the epoch) |
| `level` | `--level` |  | `LEVEL` | `1` |  |  |  | 1 (lossless): drop manual commits that change nothing, and second copies of a snapshot. 2: also drop snapshot commits that change nothing, their sources' records with them, and the commits whose every change is made again later. 3: also remove from snapshot commits the items changed again later |
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | List what would be dropped, and write nothing |

## `git seriate-fdp list`

List the snapshots

Help: `-h` 9 lines, `--help` 16 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `record_only` | `--record-only` |  |  | `false` |  |  |  | The record-only ones instead |

## `git seriate-fdp forget`

Forget snapshots: out of the history, which is rewritten from the oldest of them (every lineage's previous tip saved under refs/seriate/backups/), and out of the store; each kept, with the reason, under refs/seriate/forgotten/

Help: `-h` 14 lines, `--help` 26 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `into` | `--into` |  | `INTO` |  |  |  |  | The history branch; the current one by default |
| `reason` | `--reason` |  | `REASON` |  |  |  | required | Why: kept with each forgotten snapshot |
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | Show what would be done, and write nothing |
| `identities` | `position 1` |  | `IDENTITIES` |  |  |  | required, repeatable, several | The snapshots' identities, or globs of them |

## `git seriate-fdp prune`

Delete snapshots from the store: those matching --glob, or every one with --all, held by a history or not. A history rebuilds the snapshots it holds, without the raw forms it doesn't hold (spec 0500 S5); those held by none are lost. --dry-run lists them first. (Formerly `drop`.)

Help: `-h` 12 lines, `--help` 25 lines; spec numbers in `--help`: 1.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `glob` | `--glob` |  | `GLOB` |  |  |  |  | The snapshots matching this glob |
| `all` | `--all` |  |  | `false` |  |  |  | Every snapshot of the store, held by a history or not |
| `record_only` | `--record-only` |  |  | `false` |  |  |  | The record-only ones instead |
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | List what would be deleted, and delete nothing |

## `git seriate-fdp drop`

Hidden.

`prune`, under its former name: warns, then prunes

Help: `-h` 12 lines, `--help` 25 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `glob` | `--glob` |  | `GLOB` |  |  |  |  | The snapshots matching this glob |
| `all` | `--all` |  |  | `false` |  |  |  | Every snapshot of the store, held by a history or not |
| `record_only` | `--record-only` |  |  | `false` |  |  |  | The record-only ones instead |
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | List what would be deleted, and delete nothing |

## `git seriate-fdp import`

Copy the snapshots of other repositories, of either layout

Help: `-h` 11 lines, `--help` 17 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `repos` | `position 1` |  | `REPOS` |  |  |  | required, repeatable, several | The repositories to copy them from |

## `git seriate-fdp accept`

Take snapshots whose meeting with their history was undecided as the history's own (spec 0500 S3): recorded, with the reason, under refs/seriate/accepted

Help: `-h` 14 lines, `--help` 26 lines; spec numbers in `--help`: 1.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `reason` | `--reason` |  | `REASON` |  |  |  | required | Why: kept with each decision |
| `from` | `--from` |  | `FILE` |  |  |  |  | The decisions, as a refusal lists them, `<identity> <commit>` per line (- for standard input) |
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | Show what would be accepted, and write nothing |
| `identities` | `position 1` |  | `IDENTITIES` |  |  |  | repeatable, several | Identities of the store's undecided snapshots, or globs of them |

## `git seriate-fdp lineage`

State which producer's lineage snapshots belong to, after extracting them; `settle` sorts each lineage on its own

Help: `-h` 14 lines, `--help` 19 lines; spec numbers in `--help`: 0.

## `git seriate-fdp lineage set`

Put snapshots in lineage NAME: `set NAME IDENTITY...`, or `set --from FILE`, one `<identity> <lineage>` per line (- for standard input)

Help: `-h` 14 lines, `--help` 26 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `from` | `--from` |  | `FILE` |  |  |  |  | The statements, one `<identity> <lineage>` per line |
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | Show what would change, and write nothing |
| `name` | `position 1` |  | `NAME` |  |  |  |  | The lineage |
| `identities` | `position 2` |  | `IDENTITIES` |  |  |  | repeatable, several | The snapshots' identities |

## `git seriate-fdp lineage unset`

Put snapshots back in the default lineage

Help: `-h` 12 lines, `--help` 20 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | Show what would change, and write nothing |
| `identities` | `position 1` |  | `IDENTITIES` |  |  |  | required, repeatable, several | The snapshots' identities |

## `git seriate-fdp lineage list`

The statements in force, `<identity> <lineage>`, those of lineage NAME only when given

Help: `-h` 11 lines, `--help` 17 lines; spec numbers in `--help`: 0.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `name` | `position 1` |  | `NAME` |  |  |  |  | Only this lineage's |

## `git seriate-fdp roots`

Lay out the tips of a history's lineages for a builder, one root each, in the order given, and print the `-I` options in that order (spec 0504): a path several lineages hold comes from the first

Help: `-h` 11 lines, `--help` 22 lines; spec numbers in `--help`: 1.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `into` | `--into` |  | `INTO` |  |  |  |  | The history; the current branch's by default |
| `lineages` | `--lineage` |  | `NAME` |  |  |  | repeatable | A lineage to combine, repeatable, in order; `default` alone if none is given. Each lineage left out is said |
| `out` | `--out` |  | `DIR` |  |  |  | required | A new or empty directory: DIR/<lineage>/ for each lineage named |

## `git seriate-fdp migrate`

Move a repository of before spec 0499 to its layout: its snapshot branches under refs/seriate/snapshots/, then HISTORY, if given, to a history of lineages, HISTORY/default

Help: `-h` 13 lines, `--help` 23 lines; spec numbers in `--help`: 2.

| argument | spellings | hidden spellings | value | default | possible values | env | traits | help |
|---|---|---|---|---|---|---|---|---|
| `into` | `--into` |  | `NEW` |  |  |  |  | Write the history as NEW/default instead, leaving HISTORY as it is: for a branch that can't be deleted (protected on a server) |
| `dry_run` | `--dry-run` |  |  | `false` |  |  |  | Show what would be moved, and write nothing |
| `history` | `position 1` |  | `HISTORY` |  |  |  |  | A history of before spec 0499, a branch |

