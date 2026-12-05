<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0540 — CLIs for scripts: a closed stdout, options after the subcommand, the schema DB's paths

Status: implemented
Implemented in: 2026-12-05
App: prototext, protoscan, protoback, protolens, git-seriate, git-seriate-fdp
Refs: docs/specs/0090-cli-review.md (prototext's top-level options and
        the encode example this corrects);
        docs/specs/0155-reproto-schema-db-proto-subdir-and-protolens-proto-root-fallback.md
        (the stub directory beside `--schema-db-out`'s file)

## Background

An agent driving the tools from a shell hit three faults (reported by
prototools, 2026-12-05):

1. **`protoback --schema-db-out X.desc` writes `X.desc`, then fails
   without a path.** The graph and index go to the stub directory `X/`.
   When `X` is a file, protoback writes `X.desc`, then `create_dir_all(X)`
   fails and the bare `io::Error` prints `Error: File exists (os error
   17)`. The leftover `X.desc` makes the next step fail on the wrong file,
   and prototext then says `no hopcroft.rkyv found alongside the
   descriptor file`, naming no path either.
2. **A closed stdout exits 1.** `prototext decode … | head`, `protoscan …
   | head`: Rust ignores SIGPIPE, so the write fails with `EPIPE`; the CLIs
   report `error: writing stdout: Broken pipe` and exit 1, and `println!`
   sites panic. Under `set -o pipefail` the pipeline fails.
3. **Options rejected after the subcommand.** prototext's help shows
   `prototext encode foo.txtpb -o foo.pb`, which fails: `-o`,
   `--descriptor-set` and the other top-level options are not clap
   `global`, so they are accepted before the subcommand only. The example
   was wrong since 0090 added it; no test runs the examples.

## Goals

- **G1.** `--schema-db-out` fails before any work when its stub directory
  cannot be made, naming the path; a failed write never leaves a
  descriptor without its graph and index.
- **G2.** Every message about a missing schema-DB file names the path
  looked for.
- **G3.** A CLI whose stdout reader is gone stops quietly with exit 0.
- **G4.** prototext's and protolens's top-level options are accepted
  before or after the subcommand; every help example runs.

## Non-goals

- **N1.** Exit 141 (the default SIGPIPE death) is not what scripts under
  `pipefail` want; not restored.
- **N2.** protoback and protoscan have no clap subcommands
  (`protoback instantiate` has its own parser): nothing to make global.
  git-seriate's top-level options are already global.
- **N3.** A closed stderr is not handled: messages there are the last
  resort.

## Specification

- **S1. The stub directory first.** Before reading any input, protoback
  creates `--schema-db-out`'s parent and its stub directory `X/`, beside
  where it already creates `-O`. A failure names the path: `Error: X/:
  exists and is not a directory`, or `Error: X/: <io error>`.
- **S2. The descriptor last.** The schema DB is written graph, index, then
  `X.desc`, each failure naming its file, so a run that fails while
  writing leaves no `X.desc` that prototext would take for a DB.
- **S3. prototext names the graph's path.** `decode` (auto-inference),
  `list-schemas` and `score` say `… requires a DB-backed descriptor: no
  X/hopcroft.rkyv`, the path computed by the one function that loading
  uses.
- **S4. One closed-stdout writer.** `prototools_complete::Stdout` (the
  crate every CLI shares, its description widened to the CLIs' shared
  plumbing) is a `Write` over the locked stdout: a write or flush failing
  with `BrokenPipe` ends the process with exit 0, nothing printed; any
  other error is returned. Its `outln!`/`out!` macros are `println!`/
  `print!` over it. Every write to stdout in the six CLIs goes through
  it (git-seriate's `-` archive too); `println!` is no longer used
  there.
- **S5. Global options.** prototext: `--descriptor-set`, `-o/--output`,
  `-O/--output-root`, `-I/--input-root`, `-q/--quiet` get `global =
  true`. protolens: every top-level option but `--load-overrides`, which
  is the TUI's and would clash with `export --load-overrides`.
- **S6. The examples.** The encode example stays as written, now valid. A
  test runs each `prototext --help` example's argument list through the
  parser.

## Alternatives considered

- **Restore SIGPIPE's default action** (one line per binary): exit 141,
  which `pipefail` reports as a failure — the fault itself (N1).
- **A panic hook catching `println!`'s broken-pipe panic:** matches on
  std's panic message wording, and leaves the explicit write errors to
  handle anyway.
- **Check `BrokenPipe` where each error reaches `main`:** prototext turns
  write errors into strings before then, and each binary would repeat
  the check; one writer is one place.
- **Correct the example only:** the agent hit the same with
  `--descriptor-set` after `decode`; a tool whose options must come first
  is a trap for scripts.

## Test plan

1. `schema_db_out_stub_is_a_file` (protoback) — `X` a file: exit 1 before
   any work, the message names `X`, no `X.desc` written.
2. `missing_graph_names_its_path` (prototext) — a descriptor without its
   stub: the message names `<stem>/hopcroft.rkyv`.
3. `closed_stdout_exits_zero` — prototext `decode --raw` and protoscan,
   each writing more than a pipe holds into a closed pipe: exit 0,
   stderr empty. The other CLIs share the writer.
4. `options_after_the_subcommand` (prototext, protolens) — `-o`,
   `--descriptor-set` after the subcommand parse as before it.
5. `help_examples_parse` (prototext) — every example line of the help;
   with `the_command_line_is_consistent` (protolens), clap's own
   `debug_assert`, which release-like builds skip: a global option
   clashing with a subcommand's.

## Measured outcome

The reported cases, rerun: `--schema-db-out clash.desc` with `clash` a
file stops at once with `Error: clash/: exists and is not a directory`,
exit 1, nothing written; `prototext decode --raw big.pb | head` under
`pipefail` exits 0; `prototext encode foo.txtpb -o foo.pb` parses.
