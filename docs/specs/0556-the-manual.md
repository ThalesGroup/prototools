<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0556 — the manual: a guide in tutorials, a reference page per tool

Status: implemented
Implemented in: 2026-12-10
App: docs/manual; prototools-complete (the reference generator, the
        examples' runner); prototext, protoscan, protoback, protolens,
        git-seriate, git-seriate-fdp, prototools-mcp (their pages);
        default.nix (the examples' check)
Refs: docs/specs/0552-inventory-of-the-command-lines-and-the-server.md
        (the inventories, held to the parsers, which the reference reads
        from); docs/specs/0553-one-convention-for-the-command-lines-and-the-server.md
        (the exit codes and streams table; C6, the help's rules);
        docs/specs/0555-server-read-only-parity.md (the server's tools
        the guide and the agents' chapter teach)

## Background

The tools have help screens, man pages for five of them, and generated
inventories, but no document that teaches them. A newcomer must find
out from the help which of six command lines to start with, and what a
database, a place or a lineage is.

The man pages are half generated. `clap_mangen` renders each parser, and
each tool appends ENVIRONMENT, EXAMPLES and SEE ALSO as roff written by
hand, in four near-copies of `man.rs` (prototext, protoback, protoscan,
protolens). No test runs those examples, and nothing ties them to the
Markdown a reader would find on GitHub. git-seriate writes a page per
subcommand with no extra sections. The server has no page.

This is step 4 of the manual pass, in its cut form (the user's choice,
2026-12-10): the reference, a guide of three workflows, the examples
run in our checks, and a chapter for agents.

## Goals

- **G1.** A reader learns the tools from one place: what each is for,
  the ideas they share, and three workflows done end to end.
- **G2.** Every command the manual shows runs in our checks, with its
  output compared: the manual can't go stale, and every command line
  is run once at least (0553's smoke test).
- **G3.** One reference page per tool, and its man page, made from one
  source: the parser, plus a hand-written file for what the parser
  doesn't hold. `--help`, `man TOOL` and the manual say the same thing.
- **G4.** A chapter for a model using the tools, generic: which tool
  answers which question, how to read a partial answer, which fields
  stay stable.

## Non-goals

- **N1.** A built site (mdBook or the like). GitHub renders the
  Markdown; a site can come later from the same files.
- **N2.** Workflows beyond the three, and how-to recipes. The reference
  covers every command; the guide teaches three paths through them.
- **N3.** Changing any command's behavior. A drift the examples find is
  reported, and fixed in its own change.
- **N4.** The Python packages' documentation.
- **N5.** Client-specific setup: which file a given client reads, its
  syntax. The entry templates and the installer are prototools'
  request, not decided.

## Decisions to approve

- **D1. Plain Markdown in `docs/manual/`** (approved 2026-12-10), beside the glossary and the
  inventories.
- **D2. The extras are Markdown, one file per man page** (approved 2026-12-10):
  `<crate>/man/<page>.md`, in the crate whose binary embeds them (a
  published crate must hold what it embeds), with fixed headings (Exit status,
  Environment, Examples, See also). One renderer turns them into roff
  for the man page and into the reference page's sections. Markdown
  rather than roff, so that a writer writes one language; the subset is
  small (headings, paragraphs, lists, code blocks).
- **D3. The inventories stay** (approved 2026-12-10). They are for review: every spelling,
  hidden ones included, as tables read in diffs. The reference pages
  are for readers: visible spellings, prose.
- **D4. Examples are compared exactly** (approved 2026-12-10), after three normalizations:
  the fixture directory shown as `.`, durations masked, and a line `...`
  in the expected output matching any run of lines. Exact, so that a
  changed line is seen; the three, so that a run on another machine
  matches.
- **D5. The fixtures are text** (approved 2026-12-10), committed: `.proto` files, prototext
  messages. What an example needs in binary (a descriptor set, a
  program embedding descriptors, a store) is built at check time by
  another tool than the one the example teaches (protoc, `prototext
  encode`, a small script), never committed as binary.

## Specification

### The layout

- **S1.** `docs/manual/`:
  - `README.md`: what each tool is for, how to install, which tool
    answers which question, and the map of the manual;
  - `concepts.md`: database and scoring graph, types and verdicts,
    places and origins, stores, snapshots, lineages and histories, the
    server's roots and catalog;
  - `guide/1-scan-build-decode.md`, `guide/2-extract-settle-roots.md`,
    `guide/3-the-server.md`: the tutorials;
  - `agents.md`: the agents' chapter;
  - `reference/<tool>.md`, one per command line, and
    `reference/prototools-mcp-tools.md` for the server's tools;
  - `reference/exit-codes.md` (0553's convention, and each tool's codes
    after step 3) and `reference/environment.md`, by hand;
  - `glossary.md` and `inventory/`, as today;
  - `fixtures/` (D5): the text fixtures, their `build` script, and
    `not-run.tsv` (S10). The extras are in each crate (D2).

### The guide

- **S2.** Each tutorial follows one running example from start to end:
  - 1: a program embedding descriptors; protoscan finds them, protoback
    builds a database, prototext guesses a blob's type and decodes it,
    protolens shows its findings;
  - 2: three builds of that program; `git seriate-fdp extract` adds
    them to a store, `settle` orders them, `roots` gives the directories
    protoc takes, `retention` and `advise` read the store;
  - 3: the server started on the database of 1 and the store of 2, with
    a catalog; the same questions asked through its tools.
- **S3.** An example is a fenced block marked `console`: lines starting
  `$ ` are commands, the lines after each its expected standard output.
  A block marked `console stderr` compares standard error too, and one
  marked `console exit=N` expects exit status N (0 otherwise).
- **S4.** The server's examples are blocks marked `mcp`: the server's
  command line, then each call, `> TOOL {JSON}`, and its result as
  indented JSON, or `error: MESSAGE`, compared after the same
  normalizations.
- **S4b.** A reference page's examples are `sh` blocks: shown, not run,
  for what a check can't run (a shell's completion setup, an arbitrary
  program). Each tool's reference test parses every one of its own
  command lines with the tool's parser, so a renamed or removed option
  fails it.
- **S4c.** What a run can't reproduce is elided with a `...` line, never
  normalized further: a record's commit name (its time), the server's
  version, a cursor (the standard library's hash).

### The reference

- **S5.** `prototools_complete::manual::markdown_page(Command, extras)`
  writes a tool's page: its synopsis and description, each subcommand with its
  visible options and their help, then the extras' sections. For
  git-seriate and git-seriate-fdp, one page holds every subcommand.
- **S6.** `roff_page(Command, title, extras)` writes the man pages,
  replacing the four `man.rs` and git-seriate's own: one page per tool,
  and per subcommand for the seriation tools, as installed today; the
  extras on the top page (git-seriate's front ends set them with
  `cli::set_man_extras`). The server gets a man page too
  (`PROTOTOOLS_MCP_GEN_MAN`), installed with its package. The title line
  is ours: an empty, quoted date, so that a build gives the same bytes
  whenever it runs, and `prototools VERSION` as the source.
  `clap_mangen` leaves the empty date unquoted, and the source was read
  as the date. protoback's page opens with its warning codes, generated
  from the code as before.
- **S7.** A test per tool fails when its committed reference page is
  stale, as the inventories do; `PROTOTOOLS_INVENTORY_UPDATE=1`
  rewrites it.
- **S8.** The server's tools page is generated from `tools/list`, as its
  inventory is, in prose rather than tables, plus a hand-written part
  on roots, the catalog, the deadlines and `--stores`.

### The checks

- **S9.** `manual-examples`, a check in `ci`: the built tools on `PATH`,
  the fixtures built (D5), then every `console` and `mcp` block of the
  manual run in order, file by file, each file in a fresh copy of the
  fixtures. A failure names the file, the line, and the difference.
- **S10.** The smoke test: every visible command and subcommand the
  inventories list (made from the parsers), and every server tool; the
  check fails if one is run by no example and is not named in
  `fixtures/not-run.tsv` with its reason. `NAME *` names every command
  under NAME (the generic `git seriate`, whose commands chapter 2 runs
  through `git seriate-fdp`).

### The agents' chapter

- **S11.** `agents.md`, for a model with the server or a shell:
  - which tool answers which question, server tool and command line
    side by side;
  - the three outcomes of a call (an answer, a partial answer saying
    what is missing, an error) and how to continue a partial one;
  - what a script may rely on: the exit-code convention, the streams,
    protoscan's two stderr forms and the deprecation line, all stable
    until 1.0; the server's results read field by field, fields being
    added;
  - places: how one tool's output is the next tool's input.
  - No client named, no setup of one.

## Test plan

1. Each reference page and man page regenerated from its parser and
   extras; a changed option fails the test until regenerated.
2. Every man page, generated by the built tools, read back by `mandoc
   -T lint` in `manual-examples` with no warning but two known ones: the
   empty date, and `clap_mangen`'s breaks around an option's possible
   values.
3. `manual-examples` on the whole manual; a deliberately wrong expected
   line fails it, naming the line.
4. The smoke test's list against the parsers: a new subcommand with no
   example fails it.
5. The banned-names check on the manual, as on every change.

## Measured outcome

- **The manual:** an index, the concepts, three guide chapters, the
  agents' chapter, 8 generated reference pages and the server's tools
  page, and two pages by hand (exit codes, environment). 38 man pages.
- **The checks:** `manual-examples` runs 64 commands and 27 server
  calls, in 4 server sessions, and lints the 38 pages, in the Nix
  sandbox. 8
  exceptions in `not-run.tsv`.
- **Found while writing, and fixed here:** examples in the former roff
  extras that no longer matched the tools (a schemaless `decode` needs
  `--raw`; protoback's exit status for a missing input, changed by
  0553); the server's schema had no description for `blob` and for an
  address's `vaddr` and `len`.
- **Found, and fixed in their own change before this one was committed
  (spec 0557):**
  - `protolens export` ends its output without a newline;
  - `prototext decode --raw`'s help names `--descriptor-set`, the
    database option's former name;
  - `retention`'s summary cites a spec number (`(spec 0531)`);
  - `git seriate-fdp hints` refuses to run outside a repository, though
    it reads only the files given;
  - `forget --dry-run` reported "kept 0, rewrote N" where a snapshot
    older than the one forgotten was kept;
  - with a refused guess and no type, `protolens findings` sweeps the
    message, the server's `findings` doesn't (0553 records the
    server's as a partial answer);
  - `score` gave the settled order `edge_score -1` on the guide's three
    snapshots: a pair of equal versions, an edge each way.
