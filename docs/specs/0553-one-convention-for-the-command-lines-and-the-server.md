<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0553 — one convention for the command lines and the server

Status: implemented
Implemented in: 2026-12-09
App: prototext, protoscan, protoback, protolens, git-seriate,
        git-seriate-fdp, prototools-mcp, prototools-complete
Refs: docs/specs/0552-inventory-of-the-command-lines-and-the-server.md
        (the inventory and glossary every finding here is read from);
        docs/specs/0540-cli-closed-stdout-global-options-schema-db-paths.md
        (the closed stdout, global options after the subcommand);
        docs/specs/0543-mcp-server-for-agents.md (N4, the server
        writes nothing; S11, three-sentence descriptions)

## Background

0552's inventory and glossary show what grew one feature at a time:
- `-I` has three meanings;
- an output directory has four spellings;
- `--seed` has two meanings in one tool;
- `-C` changes directory in one tool and names a filter file in
  another;
- help is out of date in places, cites internal specs, and in three
  tools is as long with `-h` as with `--help`;
- the server spells the type `name` in one tool and `type` in the
  others.

A downstream study of the command lines (2026-12-05) found most of these
first. A manual written now would document every spelling.

This spec is step 2 of the manual pass. It states the conventions, and
lists every place the command lines and the server depart from them,
each finding classed:
- **H**: help only, no behavior change;
- **B**: a behavior change for callers.

Step 3 applies the list the user approves, in one bump. Step 4 writes
the manual.

**The user's decisions (2026-12-09), which this spec writes out:**
1. Adopt the flag dictionary, entry by entry.
2. The server's parameters follow the glossary, and the old names stay
   accepted.
3. protolens takes its subcommand first, with a hidden shim for the old
   order.
4. The database is written inside one directory, and the old layout
   stays as an alias.
5. Old names live until 1.0.
6. Exit codes are 0, 1, 2 and 3; predicates keep 0, 1 and 2.
7. Command-line twins of `address_range` and `show_type` come later.
8. The umbrella command, the Python packages and new features are out.

## Goals

- **G1.** One name per idea across the six command lines and the
  server.
- **G2.** One grammar, one set of exit codes, one rule for streams.
- **G3.** Help that says what the command does, in two sizes, with no
  internal citations.
- **G4.** Every finding classed H or B, so the user approves behavior
  changes knowingly, and callers are told of each in the release notes.

## Non-goals

- **N1.** New features (decision 8):
  - `infer` and its filters;
  - `score --against`;
  - `diff` (0549 G5);
  - several inputs to protoscan;
  - the split by section;
  - the umbrella command.
- **N2.** Command-line twins of `address_range` and `show_type`
  (decision 7).
- **N3.** The Python packages' arguments (decision 8).
- **N4.** The server's read-only parity: a separate step, after this
  one, so that its tools take the names fixed here.
- **N5.** Removing an old name before 1.0 (decision 5).

## Specification

### Conventions

- **C1. Grammar.** `tool [GLOBAL OPTIONS] SUBCOMMAND [OPTIONS] [ARGS]`.
  Top-level options are global and accepted after the subcommand, as
  0540 made them.
  - protolens: `protolens SUBCOMMAND FILE ...`. A bare `protolens FILE`
    still opens the interface. The old order (`protolens FILE export
    PATH`) is accepted by a hidden shim until 1.0.
  - protoback: `instantiate` becomes a subcommand of the parser. It is
    listed in the help, `help instantiate` works, and completion knows
    it.
    - Today's usage (`protoback [OPTIONS] FILES`) builds as before. A
      first argument spelled `instantiate` is the subcommand, as it is
      today; `./instantiate` names a file.
    - protoback's top-level options are **not global** to
      `instantiate`, and `instantiate`'s are its own.
    - Three old spellings keep a different meaning on each side, and
      each keeps its own: `--seed` (`--include` above, `--rng-seed`
      below), `--descriptor` (`--descriptor-proto` above, `--db`
      below), and `-q`.
- **C2. The flag dictionary.** One spelling per idea, everywhere it
  applies:

  | short | long | meaning | replaces (kept hidden until 1.0) |
  |---|---|---|---|
  | `-d` | `--db FILE` | the database | `--descriptor-set`, `--descriptor` (prototext, protolens, `instantiate`, the server) |
  | `-t` | `--type NAME` | the message type, leading dot optional | `TYPE` placeholder (protolens); `instantiate`'s positional stays, described |
  | `-o` | `--output FILE` | one output file, `-` for stdout | |
  | `-O` | `--out-dir DIR` | an output directory | `--output-root` (prototext, `instantiate`), `--proto-out` (protoback, protoscan), `--out` (`roots`, `advise`) |
  | | `--in-dir DIR` | the base of relative inputs (prototext) | `-I, --input-root` |
  | `-I` | `--import-root PATH` | a search root, repeatable, as `protoc -I` | `--desc-root` (protoback), `--proto-root` (protolens) |
  | `-C` | `--chdir DIR` | change directory first, as `git -C` | git-seriate's `-C` gains its long form |
  | `-f` | `--filter-config FILE` | protoback's filter file | `-C` |
  | `-j` | `--jobs N` | workers; the default, "auto", is said, not the build host's count | protoback gains `-j` |
  | `-q` | `--quiet` | less on stderr | |
  | `-v` | `--verbose` | more on stderr | git-seriate's `--verbose` gains `-v` |
  | | `--include NAME`, `--exclude NAME` | protoback's graph roots kept and cut | `-s, --seed`, `-p, --prune` |
  | | `--rng-seed N` | `instantiate`'s random seed | `--seed` |
  | | `--descriptor-proto NAME` | the `descriptor.proto` the input was compiled against | protoback `--descriptor` |
  | | `--db-out DIR` | a database written inside one directory (decision 4): `DIR/db.desc`, `DIR/hopcroft.rkyv`, `DIR/index.rkyv`, `DIR/proto/` | `--schema-db-out FILE` (old layout) |
  | | `--from FILE` | a list read from a file, `-` for stdin | `extract --files-from` |
  | | `--field PATH` | a field path (`3[2]/1`) | placeholder `FIELD` |
  | | `--lineage NAME` | a lineage | placeholder `LINEAGE` (`score`) |

  - **`--db` takes a file or a directory** (the user, 2026-12-09). A
    directory is read as `--db-out` writes it: `DIR/db.desc`, with its
    sidecars beside it in `DIR`. A file keeps the old layout, its
    sidecars in `<stem>/`.
  - **The environment variable:** `PROTOTOOLS_DB`, with
    `PROTOTEXT_DESCRIPTOR_SET` read as a fallback until 1.0 (the user,
    2026-12-09). Every
    environment variable a command reads is declared to its parser, so
    the help and the inventory show it.
  - **Placeholders** are chosen, never derived from a field's name:
    `N`, `FILE`, `DIR`, `PATH`, `NAME`, `GLOB`, `SECONDS`, `DAYS`.
  - **Secondary outputs.** `-o` is the main result. A file written
    beside it is `--X-out FILE` (`--report-out`, `--order-out`,
    `--tar-out`), and takes `-` for stdout when the main result isn't
    there.
  - **`add --builds FILE`** stays as it is. It reads build information,
    not a list of inputs, so it is not `--from`.
  - **`-q` and `-v`.** `-q` is given to every command that writes
    progress or notes to stderr in a normal run. It hides progress,
    notes and warnings, but never errors or deprecation lines (the
    user, 2026-12-09).
    - This is what `-q` already does in prototext, protoback and
      `protoback instantiate` (checked by running, 2026-12-09), so it
      changes no behavior.
    - A warning that matters to a script reaches it through the exit
      code under a policy (`--strict`, `--fail-on`). protoback also
      keeps every warning in `--report-out`.
    - **A warning that a policy turns into the failure** (exit 3) is an
      error, and is printed under `-q`. Only the warnings that caused
      the failure are printed, not every warning of the run. `-v` is given only
    where a tool has more to say (git-seriate, git-seriate-fdp). It is
    not added where it would mean nothing.
  - **`-V`, `--version`:** every tool answers both today (checked
    2026-12-09), so no finding is needed.
- **C3. Inputs.**
  - Every file argument takes `-` for stdin.
    - At most one `-` per call reads stdin, so a `-` input together
      with `--from -` is a usage error.
    - Stdin is read whole into memory, as an input file is today
      (protoscan reads its file whole).
    - `-@START..END` is refused: stdin has no place to name.
    - protolens' interface reads the terminal, so it takes no blob on
      stdin. Its subcommands do.
  - Every blob input takes `FILE@START..END` and origins, as protoscan
    prints them (0542, 0548).
- **C4. Exit codes** (decision 6):
  - 0: success, a closed stdout included;
  - 1: a domain failure (the input is wrong, nothing fits, a check
    failed);
  - 2: a usage error (clap's own code);
  - 3: a warning turned into a failure by policy (`protoback
    --fail-on`, `decode --strict`).

  - **The predicates**, in full: `prototext is-canonical`, `git
    seriate-fdp advise`, `advise --check`. Each answers 0 for yes (no
    problem, up to date) and 1 for no, and uses 2 for any error, usage
    included, as grep does.
    - `advise --strict` (with `--report`) widens what counts as a
      problem, adding what the build found and advise didn't foresee.
      It stays 1, not 3, because it changes the question, not the
      policy.
  - **Not a predicate:** `settle --verify-canon` settles, and refuses
    to record an order when an item a commit claims canonical isn't.
    That is a domain failure, exit 1, like its other failures. With
    `--dry-run` it writes nothing, and the codes are the same.
  - **A failure per input among several** (an inference that finds no
    type, an input file that isn't a descriptor) is a warning, and the
    command exits 0. The policy option (`decode --strict`,
    `protoback --fail-on`) makes it 3. Each such help says what a
    script should test: the exit code under the policy, never an empty
    stdout.
  - **A named input that can't be opened** is exit 1. The other inputs
    are still processed and written, and 1 is returned at the end.
  - **A missing import is not a missing input.** An input imports a
    file that isn't on the `-I` path, while every named file is read.
    That stays a warning (protoback's W5), exit 0, and 3 under
    `--fail-on`.
    - This is the common case: every build of one consumer's schema
      history ends this way.
    - The code tells the two apart where it loads a file:
      `protoback/src/load.rs` loads a named input with
      `ctx.importing` false and an import with it true. Both report W5
      today, through `Events::w1`.
    - A file both named and imported is a named input: it is loaded as
      one first.
  - **A usage refusal written by hand** (a bare `prune`, `--glob` with
    `--all`, an old usage refused under C7, two `*-out` options both
    `-`) is 2, as clap's are.
  - **101** (a panic) is a bug, to be reported.
- **C5. Streams.** The result goes to stdout. Diagnostics, progress and
  warnings go to stderr. A closed stdout ends the command quietly with 0
  (0540). A command whose result is files says so on stderr, and writes
  nothing on stdout unless asked.
  - **protoscan with `--out-dir`** writes an index, whether `--origin`
    is given or not. The record of what was written then lives with the
    files, not on stdout.
    - It goes to `--origins-out FILE` (C2's secondary outputs), by
      default `DIR/origins.tsv`.
    - One line per descriptor found, in scan order, with no header and
      three tab-separated columns: the name, its origin, and the file
      it is in, relative to `DIR`.
      - A second descriptor of the same name with other bytes is in
        `<name>~2.pb` (0480 S7).
      - The same bytes again name the file already written.
    - In a name or an origin, a tab, a newline and a backslash are
      written `\t`, `\n` and `\\`.
    - A descriptor whose file would be the index itself is not written.
      It is reported as an error, and the run exits 1 (C4).
  - **stderr lines a script may read.** stderr is diagnostics, but two
    of its forms are stable until 1.0, and the manual's page for
    scripts says so:
    - protoscan's `skipped PLACE: REASON`, one per member not read;
    - its members line, `protoscan: members read: ...`.

    Test 3 holds both forms. Every other stderr line may change.
  - **protoscan's listing on stdout** stays in files mode until 1.0,
    with a deprecation line on stderr.
    - Giving `--origins-out` explicitly opts in to 1.0's behavior today:
      no listing and no deprecation line. The line says so.
    - At 1.0 the listing stops in files mode.
    - With no `--out-dir`, the listing is protoscan's result and
      stays.
  - Our own scripts already don't rely on the listing in files mode
    (`scripts/upb-golden-protoscan`, 2026-12-09).
- **C6. Help.**
  - `-h` gives one line per option, in 40 lines at most (the lint's
    number).
  - `--help` gives the full text: environment variables, exit codes,
    and 3 to 5 examples that are run in our checks.
  - Neither cites a spec, nor names a former tool.
  - Every positional argument is described.
  - Options that are experimental or deprecated are hidden from `-h`
    (and deprecated ones from `--help`). So are benchmark targets
    (protolens `quit`).
  - Every tool answers `-h`, `--help`, `-V` and `--version`.
- **C7. Old names** (decision 5). A replaced spelling stays as a hidden
  alias until 1.0. Where an old usage can't keep its meaning, it is
  refused with the new spelling named; a default is never changed
  silently.
  - **On the command line**, an old spelling prints one line on stderr
    per call, in a stable form that a consumer can filter:
    `TOOL: deprecated: OLD: use NEW`. `-q` does not hide it.
  - **Old and new together** (`--db X --descriptor-set Y`) are a usage
    error, 2.
  - **protoback** reports a deprecated option as its warning W18 today.
    It now prints C7's line instead, not hidden by `-q`, and records W18
    in `--report-out` (the user, 2026-12-09).
    - A spelling this spec deprecates does not count toward `--fail-on
      W18` before 1.0. So a caller failing on W18 keeps its exit status
      with an unchanged command line, as C7 promises (the user's rule
      (a), 2026-12-09).
    - The options deprecated before this spec count, as they did.
    - `--fail-on` takes exact codes only, and no default names W18.
    - The consumer's count found no use of W18 or W5 with `--fail-on`.
  - **The environment variable:** `PROTOTEXT_DESCRIPTOR_SET` is read
    silently when `PROTOTOOLS_DB` is unset, and `--help` says so.
    - A variable is set once and read by every call, so a line on each
      call would be noise, and would be a failure for a caller that
      treats any stderr as one.
    - When both are set, `PROTOTOOLS_DB` wins, silently.
  - **A letter kept as a hidden alias** blocks its dictionary meaning in
    that tool until 1.0:
    - protoback's `-C` stays its filter file, so protoback has no
      `-C, --chdir`;
    - prototext's `-I` stays its input directory, so prototext has no
      `-I, --import-root`, which it doesn't need.
- **C8. The server.**
  - **Names:** its parameters take the dictionary's names in
    snake_case: `db` (with `descriptor_set` accepted), and `type` in
    `show_type` (with `name` accepted).
    - An old name is accepted but absent from the schema, and carries
      no notice: an agent sees no stderr.
    - The old and the new name given with different values is an
      error.
  - **Defaults:** each default is stated in the schema's `default`,
    not only in prose.
  - **Errors and results:** a call that can't answer is an error
    (`isError`). A partial answer (`omitted`, `cut`, a `none` verdict)
    is a result that says what is missing.

### Exit codes and streams today

Read from the code at 0552's commit, and checked by running where noted.
No parser knows these, so no inventory can hold them. Step 3's smoke test
(test plan 3) holds this table instead.

**What holds everywhere:**
- A usage error exits 2 (clap's code, overridden nowhere).
- Every write to stdout in the six command lines goes through
  `prototools_complete::stdout`, so a closed stdout exits 0 (0540).
  - Any other stdout error (a full disk) makes `outln!` panic, exiting
    101.
  - The writers that report instead exit 1.

| command | exit codes | stdout | stderr | `-` |
|---|---|---|---|---|
| `prototext decode` | 0; 1 error; **0 when inference fails** (ambiguous, below threshold), 1 with `--strict` | the text; nothing when inference fails | errors, the inference report | stdin only with no path; `decode -` is refused ("glob '-' matched no files"); **`-o -` writes a file named `-`** |
| `prototext encode` | 0; 1 | the bytes | errors | as decode |
| `prototext list-schemas`, `score` | 0; 1 | the ranking, the scores | errors | stdin with no path; `-` refused |
| `prototext is-canonical` | 0 canonical; 1 anomalous; 2 unreadable input; **1 also for a bad `--type`, a database or stdin error** | one report per file | errors | stdin with no path; `-` refused |
| `protoscan` | 0; 1 scan or write error; **2 for an unreadable FILE** | the names (`--origin`: name, tab, origin) | skipped members, the members line, deprecations | `-` read as a file name, exit 2 |
| `protoback` | 0; 1 failure; **2 for errors that are not usage** (a profile that fails to load, a report that can't be removed); 3 `--fail-on`; **0 for a named input that is missing or not a descriptor, and for a missing import, all three warning W5** | nothing, except `--dump-resolved-features` | the whole report: progress, phases, warnings, errors | `-` is a missing file (W5, exit 0); `--report-out -` writes a file named `-` |
| `protoback instantiate` | 0; 1; **2 for a missing database file** | each path written, unless `-q` | deprecations, errors | none |
| `protolens` (interface) | 0; 1 | the terminal | startup progress | blob `-` refused, exit 1 |
| `protolens export`, `script`, `findings` | 0; 1 (unresolved path, bad `--kind`, no scoring graph) | the rendering, the transcript, JSON lines plus a summary | warnings, errors | **`-o -` writes a file named `-`**; blob `-` refused |
| `protolens quit` | 0; 1 | nothing | the startup phases (its output) | blob `-` refused |
| git-seriate, every command | 0; 1 for any error (not a repository, the former layout) | the outcome lines | warnings, notes, refusals | see below |
| `git seriate add`, `-fdp extract` | 0, "nothing to add" included; 1 | the lines, or with `--tar-out -` the archive (the lines move to stderr) | warnings, refusals | `--tar-out -`; `extract --files-from -` |
| `git seriate settle` | 0; 1; **1 also for `--verify-canon` finding something not canonical** | moves and replays; **`--order-out -` and `--highs-*-out -` mixed into the same stream** | notes, warnings | the three `*-out` take `-`; `--start` doesn't |
| `git seriate score` | 0; 1 | the scores | warnings | `--from -` not read as stdin |
| `git seriate accept`, `lineage set` | 0; 1 | the lines | | `--from -` reads stdin |
| `git seriate-fdp hints` | 0; 1 at the first unreadable file, after earlier lines | one JSON line per file | errors | `-` refused |
| `git seriate-fdp retention` | 0; 1 | the table | **the count summary** | |
| `git seriate-fdp advise` | **1 as a verdict: an undecided problem**, even without `--strict`; `--check`: **1 when stale**; 1 for errors | the report, JSON, check lines | errors | |
| `prototools-mcp` (process) | 0 at the session's end; 1 at startup or serving failure; 2 usage | the JSON-RPC transport | `prototools-mcp: error` | |

**The server's tools** fail through three channels:
- A JSON-RPC error, for arguments that don't parse or an unknown tool.
- A result with `isError`:
  - an engine error (a path outside the roots, no scoring graph, an
    unknown type, a bad cursor, a field path that doesn't resolve);
  - a panic;
  - a call past `--deadline`, which the engine still finishes.
- A result that is partial:
  - `verdict` `none` or `ambiguous`;
  - `decoded: false` or `swept: 0` when no type was chosen;
  - `truncated` and `cursor`, `omitted`, `<key>_omitted`, `cut`;
  - in batch, `address_range` gives a failing range its own `error`
    inside a success.

  Two of these are inconsistent:
  - `show_type` with no matching type is an error, where `decode`
    with no type chosen is a result;
  - one range of `address_range` failing is an error, where the same
    range in a batch is a result.

### Findings

Each finding is classed:
- **H:** help only;
- **A:** additive (a new spelling or form; every old usage behaves as
  before);
- **B:** a behavior change. An old usage now warns, fails, exits
  differently, or writes elsewhere.

Each B is named in the release notes.

**Grammar (C1)**

| | finding | class | change |
|---|---|---|---|
| F1 | protolens takes its input before the subcommand | B | subcommand first; the old order through a hidden shim, with a deprecation line |
| F2 | `protoback instantiate` is parsed apart: absent from the help, `help instantiate` fails, `-q instantiate` fails, no completion | A | a subcommand of the parser |

**Spellings (C2)**

| | finding | class | change |
|---|---|---|---|
| F3 | the database: `--descriptor-set` (four places), hidden `--descriptor` (two) | B | `-d, --db`; old spellings hidden, warning |
| F4 | the database's environment variable | B | `PROTOTOOLS_DB`, the old one a fallback |
| F5 | an output directory in four spellings (`--output-root`, `--proto-out` twice with two formats, `--out`) | B | `-O, --out-dir` |
| F6 | prototext's `-I, --input-root` | B | `--in-dir`; `-I` and `--input-root` hidden |
| F7 | search roots: `--desc-root` (protoback), `--proto-root` (protolens) | B | `-I, --import-root` |
| F8 | git-seriate's `-C` has no long form | A | `--chdir` |
| F9 | protoback's `-C` is its filter file | B | `-f, --filter-config`; `-C` hidden, warning |
| F10 | protoback's `--jobs` has no `-j`; protolens' help prints the build host's core count as the default | A, H | `-j`; "auto" in the help |
| F11 | git-seriate's `--verbose` has no `-v` | A | `-v` |
| F12 | protoback's `-s, --seed` and `-p, --prune` | B | `--include`, `--exclude` |
| F13 | `instantiate --seed`, a random seed | B | `--rng-seed` |
| F14 | protoback's `--descriptor`, a `descriptor.proto` name, not a database | B | `--descriptor-proto` |
| F15 | `--schema-db-out X.desc` writes `X.desc` beside `X/` | A | `--db-out DIR`, everything inside; the old option and layout unchanged (decision 4); `--db DIR` reads it (C2) |
| F16 | a list from a file: `--from`, `--files-from` | B | `extract --from`; `--files-from` hidden |
| F17 | about 95 placeholders derived from field names (`INTO`, `SETTLING_DAYS`, ...) | H | chosen placeholders |
| F18 | `--field` shows `FIELD` twice and `PATH` once; `--lineage` shows `LINEAGE` once and `NAME` twice | H | `PATH`, `NAME` |
| F19 | environment variables read by hand: `PROTOBACK_PROFILE_PATH`, the database in `instantiate`, `PROTOBACK_PYTHON` | H | declared to the parser |
| F20 | the server's `show_type` takes `name`, the others `type`; `descriptor_set` | A | `type`, `db`; the old names accepted (C8) |

**Exit codes and streams (C3 to C5)**

| | finding | class | change |
|---|---|---|---|
| F21 | `-o -` writes a file named `-` (prototext `decode`, `encode`; protolens `export`, `script`, `findings`; protoback `--report-out -`) | B | `-` is stdout |
| F22 | `-` as an input is refused or read as a name (prototext, protoscan, protolens, protoback, `hints`, `score --from`, `settle --start`) | A | `-` is stdin |
| F23 | errors that are not usage exit 2 (protoscan's unreadable FILE; protoback's profile and report errors; `instantiate`'s missing database) | B | 1 |
| F24 | `is-canonical` exits 1 (its "anomalous") for a bad `--type`, a database or stdin error | B | 2 |
| F25 | `decode` exits 0 with nothing on stdout when inference fails; `--strict` gives 1; its help says "exit 1 instead of exit 2" | B, H | `--strict` gives 3 (C4); the help says what happens |
| F26 | protoback exits 0 for a named input file that is missing or can't be opened (W5) | B | 1, the other inputs still processed (C4). A missing import is unchanged: W5, exit 0 (C4) |
| F26b | protoback exits 0 for an input that opens and isn't a descriptor (W5) | H | stays a warning, 3 under `--fail-on` (C4): a caller passing a directory or a scan's output meets these in every run |
| F27 | `advise` exits 1 for an undecided problem (a verdict) and for an error alike; `--check` exits 1 when stale | B | a predicate under C4: 1 for "problems remain" or "stale", 2 for an error |
| F28 | `settle --verify-canon` exits 1 for "not canonical" and for an error alike | H | stays: it settles and refuses, which is a domain failure (C4); its help says so |
| F29 | `settle --order-out -` and `--highs-*-out -` share stdout with settle's own lines | B | settle's lines move to stderr when an `*-out` is `-`, as `add --tar-out -` does; two `*-out` options both `-` are refused, 2 |
| F30 | `retention`'s count summary is on stderr | H | stays: it is a diagnostic. Said in the help |
| F31 | `outln!` panics (exit 101) on a stdout error other than a closed pipe | B | the error is reported and the command exits 1 |
| F32 | protoback's report is on stderr, its result being files | H | stays (C5). Said in the help |
| F47 | protoscan writing files keeps no record of where each came from, except on stdout | A | `DIR/origins.tsv` (C5) |
| F48 | protoscan lists names on stdout while writing files | B | a deprecation line now, `--origins-out` to opt out; the listing stops in files mode at 1.0 (C5) |
| F49 | `advise --report FILE` departs from the `--X-out` family | B | `--report-out`; `--report` hidden |
| F50 | no `-q` in protoscan (members skipped, the members line), protolens (startup progress) or git-seriate (notes) | A | `-q` (C2) |
| F51 | `-q` would hide deprecation lines if nothing said otherwise | H | C7: it doesn't |
| F53 | `protoback --fail-on W5` never fails: a missing dependency is counted as W1 and only shown as W5, so only `--fail-on W1` fails on it, against the option's help ("the warnings of CODE, shown as Warning [CODE]"). Found in step 3 | B | a code shown as another counts under both: `--fail-on W5` fails on a missing dependency, exit 3. The "--detailed-warnings" hint is a note, hidden by `-q` (C2) |
| F52 | `instantiate`'s `-q` says it hides "per-file progress messages", while it hides its warnings too, as protoback's does | H | the help says so. Under `-q`, protoback's warnings are in `--report-out` only, except those `--fail-on` turns into the failure (C2) |

**Help (C6)**

| | finding | class | change |
|---|---|---|---|
| F33 | prototext's top-level help lacks its overview and completion instructions (the doc comment is on the wrong item) | H | moved |
| F34 | `--builtin`'s prose lists 8 of 12 values; `--move` mentions `variants:`; `protoscan --inflate` says "zip and gzip" (zstd too, 0548) | H | corrected |
| F35 | former tool names: protoback once, protolens twice | H | removed |
| F36 | removed or deprecated options shown: `--proto-variant`, `--use-variant`, `--keep-descriptor-path` | H | hidden |
| F37 | git-seriate-fdp's `--verbose` carries one command's text on every command | H | a generic text |
| F38 | no help: `settle --settling-days`, `instantiate`'s `FQDNS` | H | described |
| F39 | `-h` as long as `--help`: git-seriate, git-seriate-fdp, protoback (104 lines); `settle -h` 52 lines | H | two sizes; experimental options under their own heading, hidden from `-h` |
| F40 | spec numbers in help: protolens 17 to 21 per screen, protoback 10, `settle` 6, others 0 to 4 | H | moved to source comments |
| F41 | git-seriate-fdp's list of commands mixes one-liners and paragraphs | H | one line each |
| F42 | protolens' `quit`, a benchmark target, listed to users | H | hidden |
| F43 | protoback accepts more name prefixes than it documents | H | all documented |

**The server (C8)**

| | finding | class | change |
|---|---|---|---|
| F44 | defaults stated in prose only | H | in the schema's `default` too |
| F45 | a call past `--deadline` is an error while the engine finishes it | H | said in the description; stopping it is not in scope |
| F46 | `show_type` with no match is an error where `decode` with no type is a result; one `address_range` range failing is an error where a batched one is a result | H | kept, and documented: a question the tool can't answer (no such type, a bad range asked alone) is an error, and a batch reports per entry |

**Count:** 54 findings: 22 B, 9 A, 23 H.

**Measured against the consumers** (2026-12-09, their own counts of
their scripts):
- no consumer tests a particular exit value of the commands concerned;
- none treats stderr as a failure;
- none expects `-o -` to write a file;
- one agent recipe (3 places) reads protoscan's listing while it writes
  files, and will move to the index.

Once a missing import stays exit 0 (C4), none of the nine changes of
behavior is measured to break a consumer. The old spellings in use are
mostly in agent instructions, updated at the bump.

**The B findings, in two groups.** The approval is really about the
second.
- **They add a deprecation line, and the old usage does the same
  thing** (12): F1, F3 to F7, F9, F12 to F14, F16, F49.
- **They change what happens** (10):
  - F21: `-o -` becomes stdout;
  - F23, F24, F25: exit codes;
  - F26: a missing named input fails (a missing import doesn't);
  - F27: `advise` errors become 2;
  - F29: settle's lines move to stderr when an `*-out` is `-`;
  - F31: a stdout error exits 1 where it panicked;
  - F48: the listing ends at 1.0;
  - F53: `protoback --fail-on W5` fails on a missing dependency, as its
    help says (found in step 3; the consumers' counts didn't cover it).

F26b and F28 were B in the first draft, and are now H after review.
F47 to F53 were added after the first draft, so they are numbered last.
F53 was found while implementing, after the user's approval.

## Open questions

None. The two questions of the first draft were answered by the user on
2026-12-09:
1. The environment variable becomes `PROTOTOOLS_DB` (C2).
2. protoscan writing files records its origins in `DIR/origins.tsv`,
   and its listing on stdout stops in files mode at 1.0 (C5; F47, F48).

## Alternatives considered

- **Renaming without aliases.** Both consumers asked for one bump with
  the old names still accepted. C7 keeps them until 1.0.
- **A parseable home for protoscan's skipped members** (the index, or
  `--origin`'s listing), rather than stable stderr lines. The index lists
  descriptors, and a member not read is not one. Stating the two
  stderr forms costs nothing now; a home for them can come with 1.0.
- **Keeping `--descriptor-set` as the long name and adding `-d`.** The
  name says what the file is, not what it is for. The dictionary keeps
  it as an alias.

## Test plan

1. The inventories (0552) are regenerated, and their diff is reviewed
   against the findings list.
2. The study's lint, over every parser:
   - every positional has help;
   - no spec number or former name appears in any help;
   - `-h` fits 40 lines;
   - every placeholder is chosen.
3. The stream smoke test, for every command:
   - `| head -n 1` exits 0 with nothing on stderr;
   - `-` and `-o -` never create a file named `-`;
   - the exit codes match the table above.
4. Every help example runs.
5. One test per hidden alias:
   - it is accepted, and warns once in C7's form;
   - old and new together are refused;
   - each of `--seed`, `--descriptor` and `-q` keeps its meaning on
     each side of `instantiate` (C1);
   - the server accepts `descriptor_set` and `name`, and refuses either
     given with a different new value.
6. protoscan's index: the format of C5, a name holding a tab, a second
   descriptor of the same name, and a collision with the index.
7. `protoback [OPTIONS] FILES` is unchanged by F2, a file named
   `./instantiate` included.
8. protoback, every named file read and one import missing: W5, exit 0;
   3 under `--fail-on W5`. One named file missing among several: the
   others written, exit 1. A file both named and missing: exit 1.
9. protoscan's `skipped` and members lines keep their form (C5).
10. `-q` with a policy: `protoback -q --fail-on W5`, on an input with a
    missing import, exits 3 with the W5 line on stderr; `prototext -q
    decode --strict`, on an input whose type can't be inferred, exits 3
    with the inference report on stderr.

## Measured outcome

All 54 findings are applied, in one change. The tests of the eight
crates touched pass (2,238 before the last fixes, protoback's 423
after them), and clippy is clean.

**How the test plan is held:**
- **Test 1:** the nine inventories were regenerated, and their diff is
  the change to the command lines.
- **Tests 2 and 4:** `prototools_complete::inventory::lint` runs over
  every parser, the subcommands included, in each tool's `help_lint`
  test. It checks:
  - every visible positional is described;
  - no help cites a spec or names a former tool;
  - every placeholder is chosen;
  - `-h` is at most 40 lines;
  - every example of a help parses and uses no hidden spelling. This
    found protoback's examples still on `--seed` and `--prune`.
- **Test 3:** each tool's own tests hold it, not one smoke test across
  all commands:
  - closed stdout (0540);
  - `-o -` and `-` (prototext, protolens, protoscan);
  - the changed exit codes (prototext, protoscan, protoback,
    git-seriate, git-seriate-fdp).

  A single test over every command, checking the table above, is left
  for the manual's step.
- **Tests 5 to 10:** one test each, or several (and
  `new_deprecations_do_not_fail_the_run_before_1_0`, for rule (a)):
  - `former_spellings_warn` (prototext);
  - `the_former_spellings_still_work_and_warn` (protoscan);
  - `former_spellings_keep_their_meaning_on_each_side` and
    `test_conventions` (protoback);
  - `the_former_out_still_works` (git-seriate);
  - `former_parameter_names` (the server);
  - `out_dir_writes_the_index` and three more (protoscan);
  - `instantiate_is_a_subcommand_and_dot_slash_a_file`;
  - `a_missing_import_is_not_a_missing_input`;
  - `quiet_prints_the_warning_that_failed_the_run`;
  - `strict_is_three_and_says_why_under_quiet`.

**What -h shows:** `-h` keeps each tool's main options. The others are
in `--help` only (protoback, protolens). clap prints each option on two
lines once its help is long, so 40 lines hold about 15 options.

**F19, environment variables:** those that set an option are declared
to it (`PROTOTOOLS_DB`, `PROTOTEXT_MIN_SCORE`, `PROTOTEXT_PROTO_ROOT`).
`PROTOBACK_PROFILE_PATH` and `PROTOBACK_PYTHON` set no option, so the
man page's ENVIRONMENT section names them.

**F53 was found in step 3:** `--fail-on W5` was a dead letter.

**Infrastructure:** `prototools_complete::db` resolves the database
and its layout, and `prototools_complete::deprecated` prints C7's line.
No dependency was added, and the lock is unchanged.
