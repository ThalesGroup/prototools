<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0552 — an inventory of the command lines and the server, held to the parsers

Status: implemented
Implemented in: 2026-12-09
App: prototools-complete (inventory), prototext, protoscan, protoback,
        protolens, git-seriate, git-seriate-fdp, prototools-mcp (their
        inventory tests); docs/manual
Refs: docs/specs/0540-cli-closed-stdout-global-options-schema-db-paths.md
        (the last pass over the command lines, global options);
        docs/specs/0543-mcp-server-for-agents.md (the server's tools,
        whose `tools/list` is inventoried)

## Background

The six command lines and the server grew one feature at a time. A
downstream study of the command lines (2026-12-05) found one flag with
several meanings, one idea with several spellings, help that says one
thing while the command does another, and help citing internal specs.
Nothing lists every command, option and parameter in one place, so
neither a review nor a manual can start from the whole.

This is step 1 of the manual pass. Step 2 chooses the conventions
(0553). Step 3 applies them. Step 4 writes the manual.

## Goals

- **G1.** One inventory of every command, argument and server tool,
  made from the parsers and the server, never by hand.
- **G2.** The inventory stays true: a change to a command line or a
  tool fails a test until the inventory is regenerated, so the change
  is reviewed as a diff.
- **G3.** A glossary, by hand: one idea, every spelling in use, and the
  server's tools paired with their command-line forms.

## Non-goals

- **N1.** Choosing names or changing any command line. That is 0553 and
  the step after it.
- **N2.** Exit codes and which stream a command writes. No parser knows
  them; 0553 states them as conventions, and step 3's tests check them.
- **N3.** The Python packages.

## Specification

- **S1.** `prototools_complete::inventory::render(Command)` writes a
  command's inventory as Markdown, with:
  - one section per command and subcommand, depth first, giving its
    aliases, whether it is hidden, its summary, the line counts of `-h`
    and `--help`, and the spec numbers its `--help` cites;
  - one row per argument, giving its spellings (visible and hidden),
    placeholder, default, possible values, environment variable, traits
    (required, repeatable, counted, several, global, hidden) and help.
  - A global option is listed once, under the top command.

  `check(Command, path)` compares the rendering with the committed file,
  and `check_text` compares any text. With
  `PROTOTOOLS_INVENTORY_UPDATE` set, they rewrite the file instead. The
  module lives in prototools-complete, which every command line already
  depends on, so no dependency is added.
- **S2.** Each tool has a test named `inventory`, which builds the
  parser its binary runs and checks it against
  `docs/manual/inventory/<tool>.md`:
  - prototext;
  - protoscan;
  - protoback, plus `protoback-instantiate.md` for the subcommand
    parsed apart;
  - protolens;
  - git-seriate;
  - git-seriate-fdp;
  - prototools-mcp, for the server's own options.

  For the seriation tools, `git_seriate::cli::command::<E>(name)` is
  the parser that `run` uses.
- **S3.** prototools-mcp's `tools_inventory` test starts the server,
  takes `tools/list`, and writes `prototools-mcp-tools.md`. It gives
  each tool's description and, for each parameter: its type, whether it
  is required, its default, its bounds, its help, and the types it
  refers to.
- **S4.** `docs/manual/glossary.md` (G3) is written by hand from the
  inventory. Its observations are facts only, which 0553 classes.
- **S5.** The inventories are in the Nix workspace's fileset, so the
  tests run in `ci`. As generated files, they carry `.license`
  sidecars.

## Alternatives considered

- **Parsing `--help` output.** It sees no hidden spelling and no
  environment variable that isn't printed, and it breaks when clap's
  layout changes. The parser is the source.
- **A script outside the repository, run once.** It would describe the
  command lines on one day. A test keeps the inventory, the future lint
  and the manual's reference true after the next feature.
- **One test crate depending on every tool.** Four of the tools are
  binaries only, so their parsers can't be imported. A test beside each
  parser costs one small module each.

## Test plan

1. Each tool's `inventory` test passes against the committed file, and
   fails, naming the first differing line, when an option changes.
2. `tools_inventory` (prototools-mcp) does the same for the server.
3. `spec_numbers_counts_our_spec_numbers_only` (prototools-complete).

## Measured outcome

Nine inventories, 899 lines, generated in the time of each crate's test
build. The lock is unchanged.
