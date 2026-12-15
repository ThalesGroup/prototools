<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# The prototools manual

Tools to read protobuf where there is no `.proto` file: find the
schemas a program carries, rebuild them, decode messages with them,
and follow how a schema changed from one build to the next.

## The tools

| tool | what it answers |
|---|---|
| [protoscan](reference/protoscan.md) | Which schemas does this program carry, and where? |
| [protoback](reference/protoback.md) | What `.proto` files do these descriptors come from? It also builds the *database* the decoders use. |
| [prototext](reference/prototext.md) | What type is this message, and what does it say? Decodes to text, encodes back. |
| [protolens](reference/protolens.md) | The same, in an interactive interface; and which parts of a message another type fits better. |
| [git seriate-fdp](reference/git-seriate-fdp.md) | In what order did these builds' schemas change, and which version of each file is the newest? |
| [git seriate](reference/git-seriate.md) | The same, for files of any kind. |
| [prototools-mcp](reference/prototools-mcp.md) | All of the above, as tools for an agent, over MCP. |

## Installing

The tools build with Nix: `nix-build -A prototext` (or `protoscan`,
`protoback`, `protolens`, `git-seriate`, `git-seriate-fdp`,
`prototools-mcp`) puts each in `result/bin`, with its man page and its
shell completions. With Cargo, `cargo install --path prototext`, and so
on, gives the binaries alone. `git seriate-fdp` runs as a git
subcommand once `git-seriate-fdp` is on `PATH`.

## The manual

1. [Concepts](concepts.md): the ideas the tools share, and their words.
2. The guide, three workflows, each followed from start to end:
   1. [From a program to a decoded message](guide/1-scan-build-decode.md):
      protoscan, protoback, prototext, protolens.
   2. [The history of a schema, from many builds](guide/2-extract-settle-roots.md):
      git seriate-fdp.
   3. [The server](guide/3-the-server.md): the same questions, for an
      agent.
3. [For agents](agents.md): which tool answers which question, how to
   read its answers, and the pitfalls; then [recipes](recipes.md), each
   question answered by a sequence of the server's calls. For the
   operator, [installing the server](installing-the-server.md) for an
   agent's client, with its entry templates.
4. The reference: one page per tool, made from its parser, as its man
   page is; [the server's tools](reference/prototools-mcp-tools.md);
   [exit codes and streams](reference/exit-codes.md);
   [environment variables](reference/environment.md).
5. [The glossary](glossary.md): every idea, with every spelling the
   command lines and the server use.

Every command the guide shows runs in our checks, and its output is
what it printed there.
