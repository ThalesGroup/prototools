<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0537 — the commands as library functions, part two: score, list, forget, prune, compact, add, import

Status: implemented
Implemented in: 2026-12-05
App: git-seriate
Refs: docs/specs/0536-commands-as-library-functions.md (the shape this
        follows: plain `#[non_exhaustive]` options, a typed outcome, nothing
        printed, `commands::render`, our command line on the same path; its
        N1, what Fable's review asked of these seven),
      docs/specs/0500-a-snapshot-met-again.md (the meetings `add` and
        `import` end with; their reports and refusal),
      docs/specs/0505-backups-one-number-per-operation.md (the backup set
        `forget` and `compact` take),
      docs/specs/0507-scoring-a-given-order.md (`score`),
      docs/specs/0466-git-seriate-archives-without-a-repository.md (`add --tar-out`),
      a downstream consumer's notes of 2026-12-05 (0536 in use, nothing in
        its shape in the way; the request for these seven; its take on
        this draft, and `snapshot_from_dir`),
      Fable's reviews of 2026-12-05 (`Default` on destructive commands, the
        store after a meeting's refusal, a caller-built snapshot checked,
        `add` to an archive apart; the second look's four remarks)

## Background

0536 made `settle`, `lineage` and `roots` library functions; a downstream
front end runs its own command line on them, renders with our renderers
where our text suits it, and parses nothing (its note of 2026-12-05). For
the other seven it still hands the whole command line to `cli::run`. The
glue they need is in `dispatch`, private: choosing the comparator and the
plugins (`score`, `forget`), every printed line, the meetings' reports and
refusal (`add`, `import`), `prune`'s lost raw forms, `add`'s archive.

## Goals

- **G1.** `score`, `list`, `forget`, `prune`, `compact`, `add` and
  `import` as functions in `git_seriate::commands`, in 0536's shape (its
  S1, S2, S4, S5): options in, an outcome out, nothing printed, no
  argument vector, environment or standard input read, no exit.
- **G2.** Every line our command line prints rendered from an outcome by
  `commands::render`; our command line calls the same functions.
- **G3.** Our command line's behavior unchanged.
- **G4.** No call of a destructive function selects what it destroys by
  default: what our command line requires is a parameter, not a field.

## Non-goals

- **N1.** New behavior: no option our command line lacks (a `prune
  --dry-run`, say, is its own change).
- **N2.** `accept`, `migrate`, `drop`: not asked for. `drop`, a
  deprecated alias of `prune`, stays in `dispatch`, calling `prune`'s
  function.
- **N3.** Streaming rows: see Alternatives.
- **N4.** `prune`'s help says "snapshots the history holds", but with no
  glob it deletes every snapshot of the store, held or not
  (`store::to_prune`): a mismatch in today's command line, to decide
  apart, since fixing it changes behavior. Here `All` is spelled out
  (S2), whatever it is decided to mean.

## Specification

- **S1. The shape.** Each function takes `(repo, kit, …, &Options)` and
  returns `Result<Outcome, Error>`; options and outcomes are
  `#[non_exhaustive]`, the options' `Default` being our command line's
  defaults for what is optional.
- **S2. What a command requires is a parameter** (G4): a call cannot omit
  it, and `Default` covers only what our command line leaves optional.
  - `prune(repo, kit, selection: Prune, &PruneOptions { record_only })`,
    `enum Prune { All, Glob(String) }`: `All` is today's `prune` with no
    glob, spelled out, and its documentation says what it deletes in
    `store::to_prune`'s terms, not the help's: every snapshot of the store
    (every record-only one with `record_only`), held by a history or not
    (N4). → `PruneOutcome { deleted, raw_forms_lost }`.
  - `forget(repo, kit, identities: &[String], reason: &str,
    &ForgetOptions { into, dry_run })`: `identities` (or globs) and
    `reason` required, as on the command line; an empty `identities` is
    refused. The strings are globs, documented as such (`*` forgets every
    snapshot of the history; explicit, and `forget` takes a backup set). → `ForgetOutcome { forgotten: history::Forgotten, history,
    dry_run }` (`history`, the resolved name, for the `next:` line).
  - `compact(repo, kit, cutoff: i64, &CompactOptions { into, level,
    dry_run })`: `cutoff`, seconds since the epoch, required, as
    `--cutoff` is (the command line parses its date). Its documentation
    says: seconds since the epoch; commits built at or after it are kept,
    the history before it compacted, so a cutoff in the future compacts
    the whole history, as `--cutoff` with a future date does today (not
    refused). Not 0536's `Cutoff`: its `Auto` and `Off` mean nothing to
    `compact`, whose cutoff never depends on the clock. → `CompactOutcome { compacted:
    compact::Compacted, dry_run }`.

  `forget`, `compact` and `prune` never prompt; `forget` and `compact`'s
  dry run is their option, as today, and what they removed or would, and
  the backup set's number (0505), are in their outcomes.
- **S3. The others:**
  - `score(repo, kit, &ScoreOptions { into, lineage, order, comparator,
    window })` (`order` the identities, empty for the history's lineages;
    a `--from` file read by the command line) → `ScoreOutcome { scored:
    Vec<history::ScoredOrder>, comparator }` (the comparator's name, for
    the unreadable versions' line);
  - `list(repo, kit, &ListStoreOptions { record_only })` →
    `Vec<StoreRow>`, `StoreRow { identity }`;
  - `add(repo, kit, snapshot: store::NewSnapshot, &AddOptions {})` →
    `AddOutcome { added: store::Added, meeting: MeetingReport }`;
  - `import(repo, kit, from: &[PathBuf], &ImportOptions {})` →
    `ImportOutcome { imported: Vec<ImportedFrom>, not_attempted:
    Vec<PathBuf>, meeting }`, `ImportedFrom { from, imported:
    store::Imported }`; `from` absolute, refused otherwise (as 0536's
    `roots`).
- **S4. `add` to an archive, apart.** `add_to_archive(snapshot:
  store::NewSnapshot) -> Result<(store::Added, archive::Archive), Error>`:
  no repository in its signature, since `add --tar-out` writes nothing to
  one and holds no meeting (0466). The archive is built whole in memory,
  as `--tar-out` builds it today before writing it: the command line's
  peak is unchanged. The command line writes it to its file or standard
  output.
- **S5. A snapshot is checked, by one validator for every route**
  (`commands::check_snapshot`, run by `add` and `add_to_archive`, so on
  `read_dir`'s snapshots too). Refused, naming it: an item path that is
  absolute, or with an empty, `.` or `..` component; a path twice. An
  identity that is no valid snapshot ref name is refused where its ref is
  made, as today. An empty snapshot stays `Added::Nothing`, as today. An
  item under a `.git` component is not refused: the store rejects such an
  item itself, as it always did, with a warning (`refused (invalid: The
  .git name may never be used)`), and adds the rest (measured on the
  command line before this spec); refusing the whole snapshot instead
  would have changed `add DIR`'s behavior.
- **S6. Meetings as data.** `add` and `import` end with their meetings
  (0500). `MeetingReport` holds the snapshots refused, typed (`identity`,
  the history's snapshot met, the verdict and its reason, from
  `meet::Meeting`), and the report's lines for standard error (labels
  that differed, pins and build info not recorded): diagnostics only,
  nothing a front end must act on is only there.
  - **A refusal** is `Error::MeetingRefused(Box<Refused>)`, `Refused` a
    `#[non_exhaustive]` enum, `Add(AddOutcome)` or `Import(ImportOutcome)`,
    with `meeting()` returning the shared `MeetingReport`, so that a
    caller needs no match for the common case. Its message is today's
    (`MeetingReport::refusal`). Each `ImportedFrom` carries its own
    repository's meeting diagnostics, which the command line printed after
    that repository's line; `ImportOutcome::meeting` is the refusing
    repository's.
  - **What the store holds after it:** `add`: the refused snapshot is not
    written; store and history are as before the call. `import`: each
    repository's snapshots are all decided before any is copied, so the
    refused repository copies nothing; those before it stay imported (in
    `imported`), those after it are not attempted (`not_attempted`).
    Next, as today: settle, or forget the history's snapshot, then call
    again; the repositories imported before meet their snapshots already
    here, the same commits, and add nothing (`present`).
  - **Partial success inside an error:** `import`'s documentation says
    that an `Err(MeetingRefused)` may follow writes, those in its
    `imported`: a caller reading only the error would assume nothing was
    written.
- **S7. Renderers,** in `commands::render`, today's text line for line:
  `score`, `list`, `forget`, `prune`, `compact`, `add(o, dir, out, err)`
  and `added(added, dir, out, err)` for `add_to_archive`'s (`dir`, as
  shown, names an empty directory; with `--tar-out -` the command line
  passes standard error as `out`, as today), `import`, and `meeting(m,
  err)` for the meeting's lines.
- **S8. `cli::snapshot_from_dir`.** `snapshot_from_dir(dir, &FromDir {
  id, build_time, order_hint, group, metadata, builds }) ->
  Result<NewSnapshot, Error>`, `FromDir` `#[non_exhaustive]` with
  `Default`: `add DIR`'s snapshot as our command line builds it (the
  identity defaulting to the directory's name, the metadata pairs, the
  build info read from `builds`); in `cli`, since it reads the file system
  and the current directory, command-line work by 0536's rule.
  `read_builds` public with it. Our `add` calls it.
- **S9. Our command line** builds the options, calls the function, renders;
  `drop` calls `prune` after its warning.

## Alternatives considered

- **Typed rows through a callback or an iterator for `score` and `list`**
  (Fable's review of 0536, N1): the cores build their results whole
  (`store::list_with`, `history::score` return vectors), and `score`'s rows
  are one per lineage; a callback would stream nothing the cores hold
  back. A vector, as theirs; a callback can be added if a core ever
  streams (`#[non_exhaustive]` keeps it compatible).
- **Required arguments as fields whose default selects nothing:** works,
  but each default must be checked and tested to mean nothing; a
  parameter can't be left out at all.
- **A meeting refusal as `Ok` with a non-empty `refused`:** easy to
  ignore; today it fails the command. An error holding the outcome, as
  0536's `NotCanonical`.
- **`add` taking a directory:** the identity from the directory's
  canonical name depends on the process's current directory; the caller
  has the items, or builds them with `snapshot_from_dir`.
- **One `add` with an `archive` flag:** the repository, the meeting and
  `Added::Refused` mean nothing for an archive; two signatures say so.

## Test plan

1. Our command-line tests pass unchanged.
2. `defaults_match_the_command_line`, extended to the seven's optional
   arguments.
3. `renderers_give_the_binary_s_text`, extended: `score` (an order, the
   history), `list` (both kinds), `forget --dry-run`, `prune` (a glob;
   all), `compact --dry-run`, `add`, `add --tar-out`, `import`.
4. The destructive three cannot be called without their selection (a
   compile-time fact, held by the outside-crate test 9); `forget` with no
   identity: refused; `Prune::All` on a populated store deletes what
   today's `prune` deletes, `Prune::Glob` only what matches.
5. A meeting refusal (`add` of a snapshot its history holds otherwise):
   `Error::MeetingRefused`, `meeting()` naming the snapshot, the store
   and the history unchanged, the rendered lines today's; `import` of three
   repositories refused at the second: the first in `imported`, the third
   in `not_attempted`, nothing of the second copied; called again after
   the history's snapshot is forgotten: the first's snapshots `present`,
   nothing new from it.
6. S5's refusals, one test each: an absolute item path, an empty, `.`
   and `..` component, a `.git` component, a path twice, a malformed
   identity; and `read_dir` on a directory holding every awkward name the
   file system allows (spaces, leading dots, a `.git`, non-UTF-8 where
   possible), its snapshot through the same validator: accepted but for
   the `.git`, refused naming it.
7. `snapshot_from_dir` equals the snapshot `add DIR --id … --meta …
   --builds …` stores.
8. The child-process test of 0536, extended to the seven: the real
   streams empty.
9. From outside the crate: each options struct built from `Default` and
   set by field; each destructive function called with its parameters.

## Measured outcome

2026-12-05, x86_64-linux, quick profile.

- `git-seriate/src/commands.rs` (the seven, `check_snapshot`,
  `MeetingReport`, `Refused`) and `commands/render.rs` (their renderers);
  `cli.rs`: `snapshot_from_dir`, `FromDir`, `read_builds` public, the
  arms on the functions. `import` reads a repository of the former layout,
  as `dispatch` let it.
- Test plan 1: every test of git-seriate and git-seriate-fdp passes
  unchanged. 2: `cli::tests::defaults_match_the_command_line`, extended.
  3 to 7, 9: `git-seriate/tests/commands_two.rs` (five tests). 8: the
  child-process test of `git-seriate-fdp/tests/dominance.rs`, the seven
  added: both real streams empty.
- S5, measured: before this spec, `add DIR` of a directory holding
  `.git/HEAD` printed `warning: .git/HEAD: refused (invalid: The .git name
  may never be used)` and added the rest; it still does.
- No change to the command line's behavior.
- N4 decided since (2026-12-05) and done by spec 0538: a bare `prune`
  refused, `--glob` or `--all` required, a dry run, each snapshot no
  history holds marked; `PruneOutcome::deleted` became rows
  (`PrunedRow`).
