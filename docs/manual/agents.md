<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# For agents

This chapter is for a model that uses the tools, through the server
(prototools-mcp) or through a shell. It says which tool answers which
question, what an answer looks like when it is whole, partial or
refused, and how one answer leads to the next call. It assumes the
[concepts](concepts.md).

## Which tool for which question

| question | server tool | command line |
|---|---|---|
| How do I use these tools? This chapter, and the recipes | `guide` | |
| What does the server see: roots, databases, deadlines? | `about` | |
| Which databases are there; use one for the session | `about`, `use_db` | `-d NAME` with `PROTOTOOLS_CATALOG` |
| Which schemas does this file carry, and where? | `scan` | `protoscan --origin` |
| What type is this message? | `guess_type` | `prototext list-schemas` |
| What does it say? | `decode` | `prototext decode` |
| How well does one type fit it? | `score_type` | `prototext score` |
| Is it encoded as protobuf's libraries would? | `is_canonical` | `prototext is-canonical` |
| What does a type declare? | `show_type` | the database's `proto/` files |
| Which parts would another type fit better? | `findings` | `protolens findings` |
| Where in the file is this virtual address? | `address_range` | |
| Where do a program's descriptors come from? | `hints` | `git seriate-fdp hints` |
| What does a store hold, in what order? | `store_list`, `store_lineage_list`, `store_score`, `store_roots` | `git seriate-fdp list`, `lineage list`, `score`, `roots` |
| What would a command do to a store? | `store_settle`, `store_forget`, `store_prune`, ... | the same command with `--dry-run` |

The server never writes. A store tool that previews a command shows
what it would do; running it is the operator's decision.

## Three outcomes

A call, or a command, ends in one of three ways.

- **An answer.** The result holds what was asked. A server result also
  names the `database` that answered: check it is the one you meant.
- **A partial answer**, which says what is missing. Read it before
  concluding anything:
  - `verdict` `none` (no type fits well enough) or `ambiguous` (several
    fit as well), and `tied`: the guess was refused. `decode` then
    decodes nothing; `findings` sweeps with no type at the root, every
    node then a candidate for another type. Give `type` to decode as a
    type anyway, or `candidates` to choose among fewer types;
  - `truncated` with a `cursor`: call again with the same arguments and
    the `cursor`, for the rest;
  - `omitted`, `KEY_omitted`, `cut`: a list cut to fit the result's size,
    or a message nested deeper than `max_depth`;
  - on the command line, `prototext decode` prints nothing and exits 0
    when it refuses a guess; its report is on standard error. Pass
    `--strict` to make that exit 3.
- **An error** (the server: `isError`; the command line: exit 1 or 2).
  The message names the value given and what it was resolved against:
  a path and the root, a database and the catalog's entries. Fix the
  argument; don't retry it unchanged.

A call past its deadline fails, but the server finishes its work before
the next call: a retry of the same call waits for it. `scan`, `hints`
and the store tools run beside the others, under a longer deadline.

## One answer leads to the next call

Places chain the tools together (see [concepts](concepts.md#places)):

1. `scan` a program: each descriptor's `place`, `FILE@ORIGIN`.
2. `decode` a place as `google.protobuf.FileDescriptorProto` to read the
   schema it holds; or build a database from the program with protoback,
   which the operator names to the server.
3. `guess_type` a message's bytes; if the verdict is clear, `decode` it.
4. `decode` gives each `bytes` field's payload as a place: `guess_type`
   or `decode` it in turn, when it holds a message.
5. `findings` lists the nodes another type fits better, each with its
   `path` for `decode`'s `field` and its `range`, a place.
6. `show_type` describes a type a result names.

A path in a call is relative to the server's first root, and must lie
under a root: give the places a result gave, as they are.

The [recipes](recipes.md) follow these chains on examples: from a
disassembler's address to a message, into a compressed member, past a
refused guess, into one field, and past a cut result.

## Pitfalls

- **A short blob fits many types.** `clear` says one type fits better
  than the others, not that it fits much: two bytes can be guessed
  `clear` on one matched field ([recipe 6](recipes.md#6-how-much-a-verdict-is-worth)).
  Read `matched` against the blob's `len`, and let the context confirm.
- **`none` is about the database, not the bytes.** No type of this
  database fits; the program's own database may hold one. Build it from
  the descriptors `scan` finds
  ([recipe 2](recipes.md#2-the-schemas-inside-a-compressed-member)).
- **`address_range` gives the file's bytes,** not memory as the program
  sees it: relocations are not applied, and an address in `.bss` or the
  heap has no bytes in the file, which the result says.
- **A database without its scoring graph** decodes with a `type`, but
  can't guess: `about` and every result's `database` say `graph`.
- **Check `database` before comparing two answers.** A call's `db`, the
  session's `use_db` and the operator's `--db` can differ, and a server
  restarted by its client has forgotten `use_db`.
- **A cut answer says so:** `truncated` with a `cursor`, `omitted`, or
  `cut` on a message nested deeper than `max_depth`. `findings` stops
  before the deadline and returns what it has, with a `cursor`; a
  conclusion drawn before the end of the list may be wrong.
- **Paths:** relative to the server's first root, not to the client's
  working directory. A place from a result is passed back unchanged.
- **The command line's database comes from the environment, silently.**
  `PROTOTOOLS_DB` (or an older name, [environment](reference/environment.md))
  names it when `--db` doesn't, and a shell that sets another one wins.
  The server's `about` says which database it uses; on the command
  line, pass `--db`.
- **When a raw decode and a typed one disagree,** the raw one shows the
  bytes: `prototext decode --raw` needs no schema. Recheck the type
  rather than the bytes.
- **No tool diffs two messages field by field.** Decode both to text
  and diff that (reordered repeated fields show as changes), or compare
  by key in a script. Two snapshots' schemas in a store diff with `git
  diff`.
- **A script that aggregates many messages** (a repeated field over a
  corpus) reads the decoded fields as data rather than parsing the text
  output: the Python binding's `prototext_codec_lib.decode_fields`
  returns them as a list.
- **protolens with no subcommand opens an interactive viewer,** which an
  agent can't use: use its subcommands (`findings`, `export`) or the
  server.
- **More traps, by task:** going from a disassembler to bytes
  ([recipe 1](recipes.md#1-from-a-disassemblers-address-to-a-message)),
  several copies of one schema in a program
  ([recipe 2](recipes.md#2-the-schemas-inside-a-compressed-member)), a
  guess that won't narrow
  ([recipe 7](recipes.md#7-narrowing-a-guess-further)), unknown parts
  in `findings` ([recipe 8](recipes.md#8-findings-on-a-message-with-unknown-parts)),
  a field unknown to one database
  ([recipe 9](recipes.md#9-one-database-against-another)).

## What a script may rely on

- Exit codes follow one convention in every command line, and the
  predicates (`is-canonical`, `advise`) answer 0 or 1, and 2 for an
  error: [exit codes](reference/exit-codes.md).
- Standard output holds the answer; standard error holds progress,
  warnings and errors. A closed standard output is not an error.
- protoscan keeps two line forms on standard error until 1.0: `skipped
  PLACE: REASON`, and `protoscan: members read: ...`.
- An old spelling of an option keeps working until 1.0, and prints
  `TOOL: deprecated: OLD: use NEW` on standard error.
- The server's results are JSON objects. Read the fields you need, and
  ignore the others: fields may be added.
