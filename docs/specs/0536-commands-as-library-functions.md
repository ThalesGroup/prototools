<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0536 — the commands as library functions: settle, lineage, roots

Status: implemented
Implemented in: 2026-12-05
App: git-seriate
Refs: docs/specs/0452-git-seriate-the-store-and-the-history.md (S8, the
        command line; S2, the kit),
      docs/specs/0453-git-seriate-fdp-descriptors-from-executables.md (S1:
        the command line as a library entry point, `cli::run`),
      docs/specs/0499-lineages-a-producer-s-snapshots-sorted-apart.md (S1,
        `lineage set`, `unset`, `list`),
      docs/specs/0504-the-combined-tip-in-an-order-the-user-gives.md
        (`roots`),
      docs/specs/0505-backups-one-number-per-operation.md (S6, the backups
        line),
      a downstream consumer's notes of 2026-12-05 (the request: one function
        per command, a plain options struct, a typed result; its take),
      Fable's review of 2026-12-05 (outcomes and renderers, refusals as
        data, typed statements, `#[non_exhaustive]`, the child-process
        test)

## Background

A front end can run our command line whole (`cli::run`, 0453 S1), or call
the cores: `history::settle`, `lineage::state`, `combine::roots` are
public. What surrounds each call is not: building the options from the
arguments, choosing the comparator, the refusals (`--highs-limit`,
`--highs-sources` without dominance, an identity named twice in `--start`),
reading `--from`, writing the order and arrow files, and every line the
command prints. That is `dispatch`, about 550 lines of `git-seriate/src/
cli.rs`, private.

A downstream consumer is giving its tool a command line of its own (its
commands, options, defaults and help), every command calling our
libraries, none parsing our output. Without the glue as a library it would
copy 600–700 lines of `cli.rs` and follow every change to it. It asked for
ten commands; this spec does the three its update runs each time, the
user's call (2026-12-05): a second spec does the other seven in the same
shape.

## Goals

- **G1.** `settle`, `lineage` (`set`, `unset`, `list`) and `roots` as
  public functions: options in, a typed outcome out, nothing printed.
- **G2.** Nothing a front end needs exists only as text: every line our
  command line prints is rendered from the outcome, by a public renderer.
- **G3.** One code path: our command line calls the same functions and
  renderers, so a front end's commands and ours cannot drift.
- **G4.** Our command line's behavior unchanged: same output, same
  streams, same exit status, same refusals.

## Non-goals

- **N1.** The other seven commands (score, list, forget, prune, compact,
  add, import): the next spec, same shape. Noted for it (Fable's review):
  `score` and `list` give typed rows through a callback or an iterator,
  not a text writer nor one vector; `forget`, `prune`, `compact` never
  prompt, a dry run is an option, and what was removed and the backup's
  number (0505) are in the outcome; `add` and `import` take typed inputs
  with S3's origin rule.
- **N2.** `accept`, `migrate`, `drop`: not asked for; they stay in
  `dispatch`.
- **N3.** Argument parsing for a front end: `clap` stays in `cli.rs`; the
  functions take typed values, never strings to parse.
- **N4.** Stability promises beyond our usual: the module follows our
  revisions like every public module; a consumer bumps as today. S2's
  `#[non_exhaustive]` keeps an added option from breaking its build.

## Specification

- **S1. The module.** `git_seriate::commands`, public, one function per
  command, each returning an outcome:
  - `settle(repo, kit, &SettleOptions) -> Result<SettleOutcome, Error>`:
    the core's `history::Settled`, and what the command line reports
    beside it (starting-order identities and arrow pairs ignored, whether
    it was a dry run, the `--stats` reports);
  - `lineage_list(repo, kit, &ListOptions) -> Result<Vec<LineageRow>,
    Error>` (the kit for the former layout's check),
    `LineageRow { identity, lineage }`;
  - `lineage_set(repo, kit, &SetOptions) -> Result<SetOutcome, Error>`:
    the core's `lineage::Stated` and whether it was a dry run;
  - `roots(repo, kit, &RootsOptions) -> Result<RootsOutcome, Error>`: the
    directories, in order, and the order (`combine::Order`: the lineages
    combined, those left out with their number of files).

  Each function refuses a repository of the former layout itself
  (`refuse_former_layout`), as `dispatch` does before it. None reads the
  argument vector, an environment variable or standard input, none exits
  the process, and none writes to the process's streams: anything it would
  say is in its outcome or its error. `settle`'s output files
  (`--order-out`, `--highs-arrows-out`, `--highs-verdicts-out`) are
  renderings of the outcome (S4), written by the command line: the
  options only say what the highs phase keeps for them. The one path a
  function takes, `roots`' directory, must be absolute: a relative one is
  refused, so no function depends on the process's current directory;
  `cli.rs` makes it absolute against it, and prints the roots under the
  path as given, as always.
- **S2. Options.** Plain structs, no `clap`, every field public, `Debug`,
  `Clone`, `PartialEq`, `#[non_exhaustive]`, and `Default` equal to our
  command line's defaults with no argument given. A front end starts from
  `Default` and assigns the fields it offers: a struct literal, even with
  `..Default::default()`, is not allowed from outside the crate, and an
  option we add then never breaks its build. The outcome structs are
  `#[non_exhaustive]` too.
  - **Typed:** a cutoff is `Cutoff`, a window a `Duration`, a comparator a
    name (`Option<String>`, resolved against the kit as `--comparator` is),
    the starting order a `history::Start`, the verdict pairs a list.
  - **Research options nested:** `SettleOptions { into, cutoff,
    settling_days, dry_run, verify_canon, stats, branches, research }`,
    `research: SettleResearch` holding `--phase`, `--highs-*`,
    `--separate-producers`, `--start`, `--comparator`, `--window`: our command line needs them, a front end leaves the nested
    struct at `Default`, and their churn stays out of the main one.
  - **The split:** parsing a string (a date, a number of days, a list of
    sources, a statements text, an order or arrows file) stays on the
    command line; every other check moves into the function
    (`--highs-limit` positive, `--highs-sources` deps or pins needing a
    dominance plugin, an identity named twice in the starting order, a
    lineage name). The command line still refuses an identity named twice
    in its `--start` file, naming the file as always; the function's own
    refusal, for a front end, reads `the starting order: ID is named
    twice`.
- **S3. `lineage set`'s statements, typed.** `SetOptions { statements:
  Vec<(identity, lineage)>, origin, dry_run }`; `lineage::parse_statements`
  (public already) parses a text, for `cli.rs` and any front end. `unset`
  is statements to the default lineage. The origin names the record's
  message, from a fixed set, never a caller's string (a string could carry
  a local path, which the record excludes):
  - `Named` (`set NAME`), `Unset` (`unset`), `Stdin` (`set --from -`),
    `File` (`set --from FILE`): as today;
  - `Caller`: `set by a front end`, for statements from neither a file nor
    standard input, e.g. a front end's from `retention`.
- **S4. Renderers.** `commands::render`, public, per outcome, writing
  today's text line for line: `settle(o, out, err)`, `lineage_set(o,
  out)`, `lineage_list(rows, out)`, `roots(o, out, err)`, and `saved`, the
  backups line (`out` what our command line prints on standard output,
  `err` on standard error, `&mut dyn Write`, a write error an
  `Error::Io`). One renderer writes both streams, so that each stream's
  lines keep today's order relative to the other's as well (settle
  interleaves them per lineage). `order`, `arrows`, `verdicts` and
  `stats` give the output files' and `--stats`' text. The module's doc
  comment shows one buffer behind both writers. Nothing our command line prints needs to appear
  before the command ends (checked: today every line is printed after the
  core returns), so the functions take no writer. If one ever reports
  progress while it runs, it is an option (`#[non_exhaustive]` keeps that
  addition compatible), its writer `Send`.
- **S5. Our command line.** `dispatch` builds the options from its
  arguments, calls the function, then the renderers on stdout and stderr,
  unlocked; it keeps only what is the command line's own (parsing, reading
  `--from`, absolute paths, the exit status).
- **S6. Refusals as data.** Errors are our `Error`. A refusal that today
  prints items before failing carries them: `settle`'s items not
  canonical are a variant holding the items and the `SettleOutcome` (the
  history was written before the check, as today); the renderers print
  today's lines from it, and the command line exits as today. A front end
  words its own message from the items.

## Alternatives considered

- **Writers passed to the functions (`Out { out, err }`, this draft's
  first form; one writer, the consumer's):** the text would be the only
  form of some of what a front end needs (the moves, the backups number,
  `recorded in`), so it would parse it again. Outcomes plus renderers keep
  both: data for the front end, the same text for our command line.
- **Messages returned as lines:** text again, to be parsed.
- **Options with `clap` derives, shared:** puts our flag names and help in
  the consumer's interface, which it has chosen to define itself.
- **Exhaustive option structs:** a literal breaks at every option we add,
  and we add them often.
- **A caller-named origin (`Command(String)`):** names what stated the
  lineages, but lets a caller's string into a shared record.
- **The consumer copying the glue:** the drift this exists to prevent.

## Test plan

1. Our command-line tests (`git-seriate/tests/settle.rs`, `lineage.rs`,
   `roots.rs`, and git-seriate-fdp's through `cli::run`) pass unchanged:
   same output, same streams.
2. `defaults_match_the_command_line`: each options struct from `Default`
   equals the one `dispatch` builds from no optional argument.
3. `renderers_give_the_binary_s_text`: for each function, its outcome
   rendered equals what the binary printed on stdout and on stderr, on the
   same repository.
4. `nothing_on_the_process_s_streams`: each function run in a child
   process, with git-seriate-fdp's dominance plugin and the highs phase's
   solver in the settle run: the child's real stdout and stderr are empty.
5. The moved refusals: a non-positive highs limit, deps without dominance,
   an identity twice in the starting order, a relative output path:
   refused by the function; `settle`'s items not canonical: the variant
   holds them, and the rendered lines equal today's.
6. `lineage_set` with origin `Stdin`: the record's message reads `set
   --from -`; with origin `Caller`: `set by a front end`.
7. A repository of the former layout: refused by each function.
8. From outside the crate (an integration test): each options struct built
   from `Default` and set by field compiles; the shape S2 promises.

## Measured outcome

2026-12-05, x86_64-linux, quick profile.

- `git-seriate/src/commands.rs` (the functions, options, outcomes) and
  `commands/render.rs` (the renderers, moved from `cli.rs` with the
  output files' text and `--stats`): `cli.rs` from 1,964 to 1,512 lines.
- Test plan 1: every test of git-seriate and git-seriate-fdp passes
  unchanged. 2: `cli::tests::defaults_match_the_command_line`. 3, 5 (but
  the item not canonical), 6, 7, 8: `git-seriate/tests/commands.rs`, its
  renderer test on a dry-run settle with a move and `--stats`, a dry-run
  `lineage set`, `lineage list`, and `roots` leaving a lineage out. 5's
  item not canonical: `tests/canon.rs`,
  `not_canonical_items_are_data_in_the_refusal`. 4:
  `git-seriate-fdp/tests/dominance.rs`, `nothing_on_the_process_s_streams`,
  settle with the highs phase on deps and containment, then the three
  others: both real streams empty; with an `eprintln!` planted in
  `roots`, it fails.
- One visible change: a refusal naming `roots`' directory (`not empty`)
  names it absolute, the function's path; the `-I` lines are unchanged.
