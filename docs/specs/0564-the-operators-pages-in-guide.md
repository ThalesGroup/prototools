<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0564 — The operator's pages, served by `guide`

Status: implemented
Implemented in: 2026-12-15
App: prototools-mcp
Refs: docs/specs/0562-the-server-serves-the-agents-guide.md (`guide`,
        its sections, cursor, links and resources),
        docs/specs/0558-the-servers-entry-templates.md (the operator's
        page, which documents the option)

## Background

Since 0562 the server serves its own guide, at its revision. A
downstream user moved everything generic in their agents' guide to
links into ours: their guide went from 424 to 244 lines. What remains is
knowledge about their data, the same on every machine: what their large
database lacks, the descriptor package their schemas use, command-line
recipes their agents run beside the server, traps met with their data.

That text still travels as a file copied into each workspace, and the
copies drift: one had lost an argument's name, which an agent then
called the server without; another still carries a field name since
corrected. They asked for the server to serve an operator's pages beside
ours.

## Goals

- **G1.** Whoever starts the server can add pages that `guide` serves
  beside the server's own: listed, read by page and section, continued
  with a cursor, as resources.
- **G2.** An agent tells the operator's pages from the server's.
- **G3.** Links work within and across both sets.
- **G4.** A mistake shows at start: a page that can't be read, a name
  taken twice.

## Non-goals

- **N1. Pages reloaded while the server runs.** Read once, at start, as
  the catalog is.
- **N2. Pages from the catalog file.** The catalog names databases; an
  option works without one (D1).
- **N3. Search, or replacing a page of the server's.**

## Specification

- **S1. The option** `--guide-dir DIR`, repeatable, env
  `PROTOTOOLS_GUIDE_DIR` (one directory): every `*.md` file directly in
  DIR is a page, named after its file (`data.md` is `data`). A relative
  DIR is relative to the working directory, as `--root` is. DIR need not
  be under a root.
- **S2. Read at start, and checked:**
  - a page over 256 KiB, not UTF-8, or that can't be read: the server
    doesn't start, naming the file;
  - a name the server's pages use (`agents`, `recipes`, `concepts`,
    `glossary`), or a name two directories both give: the same, naming
    both files;
  - no `*.md` in a DIR: a warning on stderr, and the server starts;
  - a `guide:PAGE#SECTION` link in an operator's page naming no page or
    no section: a warning on stderr naming the page and the link; the
    server starts (the operator's text is theirs to fix).
- **S3. `guide` with no argument** lists every page, the server's first,
  each with `source`: `server` or `operator`. An operator's page also
  gives the directory it came from. The rest of `guide` (page, section,
  link as `page`, cursor) is the same for both.
- **S4. Resources:** an operator's page is `prototools-mcp://guide/NAME`
  too, its description saying it is the operator's.
- **S5. The instructions,** when operator pages exist, gain a sentence
  after the first: "This installation adds pages: NAME, NAME (`guide`
  lists them)."
- **S6. `about`** reports the guide directories and the pages read from
  them.
- **S7. The operator's page** (0558) and the server's reference say how
  to write such a page: a Markdown file, `#` and `##` headings for its
  sections, links to the server's pages as `guide:PAGE#SECTION`.

## Decisions

- **D1. An option** rather than a `[guide]` table in the catalog: the
  catalog is for databases, and an operator with one database has no
  catalog. The downstream's wrapper passes options already.
- **D2. Refuse at start** a clash or an unreadable page, rather than
  serving what can be served: a page silently missing is the drift this
  removes. A broken link only warns: the page is still useful.
- **D3. Pages as whole files,** read into memory: an operator's pages
  are few and short, and `--max-result` still cuts a long one with a
  cursor. The 256 KiB limit keeps a wrong DIR from loading a corpus.

## Test plan

1. `guide_dir` (the server's tests): two directories, three pages; the
   list with `source`, a page and a section of the operator's, a link
   from an operator's page into `recipes` and one back, a resource read,
   the instructions' sentence, `about`.
2. `guide_dir_refused`: a page named `agents`, the same name in two
   directories, a non-UTF-8 page, a page over the limit: the server
   exits 1, as for a catalog it can't read, naming the file(s).
3. `guide_dir_warns`: an empty directory, a broken link: the server
   starts, and stderr names them.
4. The inventory and the server's reference gain the option; the
   environment page gains `PROTOTOOLS_GUIDE_DIR`.

## Measured outcome

- The tests of the plan pass, with every other test of the server.
- A link from an operator's page into the server's (`guide:recipes#7-…`)
  and one between two operator directories resolve, by `page` as
  written; a link that leads nowhere warns at start, naming the page.
- The server's 4 pages and the operator's are one set: the cursor, the
  sections and the resources needed no change of their own.
