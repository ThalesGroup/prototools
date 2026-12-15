<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0562 — The server serves the agents' guide

Status: implemented
Implemented in: 2026-12-15
App: prototools-mcp, docs/manual
Refs: docs/specs/0556-the-manual.md (`agents.md`, the generated tools
        reference and its inventory test),
        docs/specs/0559-recipes-and-pitfalls-for-agents.md,
        docs/specs/0561-what-the-agents-guide-lacked.md (the recipes and
        pitfalls served; `manual-links`),
        docs/specs/0558-the-servers-entry-templates.md (the operator's
        part of the same request)

## Background

The agents' guide (`agents.md`, `recipes.md`, and the pages they rely
on) is in the repository. A downstream user's workspaces copy it so that
their agents can read it, and each copy drifts at the next upgrade of
the server. An agent can't tell which revision of the guide matches the
server it talks to.

The server is what the agent already reaches, at the right revision.
MCP offers two ways for a server to give text: **resources**, which
many clients show to the model only when the user attaches one, or not
at all; and **tools**, which every client offers the model. The server
also sends **instructions** when a client connects, which most clients
put before the model.

## Goals

- **G1.** The agent reads the guide from the server it uses: a tool,
  `guide`, lists the pages and their sections and returns one.
- **G2.** The same pages as MCP resources, for the clients that use
  them.
- **G3.** The server's instructions say, in one sentence, that `guide`
  exists and when to call it.
- **G4.** The pages served are the manual's, at the server's revision:
  a test fails when they differ.

## Non-goals

- **N1. The tutorials and the command lines' reference.** They teach the
  command lines, to a person; the agent's pages say which command does
  what, and `--help` says the rest.
- **N2. Search.** The pages are few and short (S1); a section list is
  enough.
- **N3. A prompt** (MCP's prompts). It would need the client to offer it
  and the user to pick it.

## Specification

- **S1. The pages served**, by name:
  - `agents`: `agents.md`, which tool for which question, outcomes,
    pitfalls;
  - `recipes`: `recipes.md`;
  - `concepts`: `concepts.md`;
  - `glossary`: `glossary.md`.

  About 45 KB in all, the largest page 20 KB. Not served: the tools'
  reference (its content is what `tools/list` already gives), the
  tutorials (N1), the operator's page (0558).
- **S2. The copy in the crate:** `prototools-mcp/guide/NAME.md`, made
  from the manual's page by:
  - dropping its SPDX comment;
  - rewriting each link to another served page as `guide:NAME` or
    `guide:NAME#SECTION`, which the agent passes to `guide`;
  - rewriting each link to a page not served as its text, with the
    page's path in the manual after it, in parentheses
    (`the server's tutorial (docs/manual/guide/3-the-server.md)`).

  The copy is embedded with `include_str!`: a crate published alone
  can't reach `docs/manual/`. It is generated, like the tools' reference
  pages: `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it.
- **S3. The tool `guide`:**
  - no argument: the pages, each with its title and its sections
    (heading text and anchor), and the server's version;
  - `page`: that page's text, Markdown;
  - `page` and `section` (an anchor, as the list and the rewritten
    links give it): that section, its subsections included; a link as
    the pages write it, `guide:PAGE#SECTION`, is taken as `page`;
  - a page past the result limit is cut at a section boundary, with
    `truncated` and a `cursor`, as `decode` does; the same call with the
    `cursor` continues;
  - an unknown page or section fails (isError), naming the pages or the
    page's sections.

  It reads no file, needs no database, and runs under the short
  deadline.
- **S4. The resources:** each page as `prototools-mcp://guide/NAME`,
  MIME `text/markdown`, listed by `resources/list` and read whole by
  `resources/read`. The server's capabilities add `resources`.
- **S5. The instructions** gain one sentence, first: "Call `guide` for
  how to use these tools: which tool answers which question, recipes,
  and the traps."
- **S6. The manual:**
  - the tools' reference and its inventory gain `guide` (generated);
  - `agents.md`'s table gains a first row: how to use these tools,
    `guide`;
  - the server's tutorial gains a section, "Its guide, for the model",
    which calls `guide` for the list and for one section, run by
    `manual-examples` like every tool.

## Decisions

- **D1. A tool first, resources too,** rather than resources alone: a
  resource the model never sees serves no one. The resources cost a few
  lines, for clients that attach them.
- **D2. The pages of S1,** rather than the whole manual: they are what an
  agent acts on. The glossary is in because the other pages use its
  words; the concepts because `agents.md` assumes them.
- **D3. A generated copy in the crate,** checked against the manual,
  rather than embedding `docs/manual/` by a path outside the crate: the
  crate is published alone, and Nix builds it from its own fileset (the
  copy must be in it).
- **D4. Links rewritten to `guide:`** rather than left as file paths an
  agent can't open, or dropped.

## Test plan

1. `guide_copy_is_current` (prototools-mcp's tests): S2 applied to the
   manual's pages gives the crate's copy, byte for byte; else it fails,
   naming `PROTOTOOLS_INVENTORY_UPDATE=1`.
2. `guide_links_resolve`: every `guide:` link names a page served, and a
   section of it.
3. `guide_tool` (the server's tests): the list, a page, a section, a page
   cut with a cursor and continued (a small `--max-result`), an unknown
   page and an unknown section.
4. `guide_resources`: `resources/list` lists the four pages,
   `resources/read` returns each page's text.
5. The instructions start with S5's sentence; `tools_reference` and
   `tools_inventory` (0556) hold `guide`; `manual-examples` runs it.

## Measured outcome

- rmcp 3.12 serves resources as S4 says (`list_resources`,
  `read_resource`, `enable_resources`).
- The pages served are 45 KB in all: `agents` 8 KB, `recipes` 20 KB,
  `concepts` 5 KB, `glossary` 12 KB.
- With `--max-result 4096`, `recipes` comes in more than four calls,
  each under 4 KB, and the pieces joined are the page (`guide_tool`).
- The tests of the plan pass, `manual-examples` runs `guide`, and
  `manual-links` finds the manual's 43 links resolved.
