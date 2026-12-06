<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0547 — after run 4: paths against the root, findings by size and kind, address ranges in batch

Status: implemented
Implemented in: 2026-12-06
App: prototools-mcp, protolens (findings), prototools-findings, protoscan
Refs: docs/specs/0543-mcp-server-for-agents.md (the server, its S3 roots,
        S8 address_range, S15 findings and S16 the protolens command,
        amended here);
        docs/specs/0480-fdp-scan-inflates-members.md (the members
        `--inflate` reads, counted here)

## Background

prototools measured 0543 on a real task (run 4 against run 3, same agent,
same task): 30 CLI commands down to 5, uncached input tokens from 4.9 M
to 1.1 M, no wrong decode. It also met four rough edges:

1. **Relative paths.** The server resolves a relative path from its
   working directory, which is wherever the MCP client started it, not
   from `--root`. The agent's first two calls, relative to the root,
   failed with `No such file or directory`, naming the path but not what
   it was relative to.
2. **findings' budget spent on small ties.** On a 14 KB message, the
   200-node budget went to 16-to-30-byte submessages, each tying with 700
   to 6,800 types. The agent wanted the mismatches, on the large nodes.
3. **address_range one at a time.** A table of 196 entries meant 196
   calls; the agent wrote a script instead and never used the tool.
4. **`protoscan --inflate` is silent** on whether it found any
   compressed member: no output looks the same as nothing found.

And one fact for address_range's description: a pointer in a table
relocated with RELR keeps its link-time address on disk (RELR relocates
in place); only RELA slots are zero on disk, their addend being in the
relocation. So address_range converts RELR-relocated pointers as they
are.

## Goals

- **G1.** A relative path in a call is relative to the server's first
  root; every path error says what the path was taken relative to.
- **G2.** findings sweeps only the nodes in a size range, so the budget
  goes to them; and can list only one kind of finding.
- **G3.** address_range converts many addresses in one call.
- **G4.** address_range's description says which pointers on disk it
  converts as they are (RELR) and which are zero (RELA).
- **G5.** `protoscan --inflate` says what members it read and skipped.

## Non-goals

- **N1.** Making `--inflate` faster. prototools measured 3 min 38 s
  against 15 s for the same results on a 390 MB binary; the cause is
  unknown and needs profiling first (revision B).
- **N2.** A kind filter that saves work. A node's verdict needs its
  scores against every type, so `kind` filters the answer, not the
  sweep: `min_len` is what saves the budget.
- **N3.** Relocating on read: address_range keeps reading the bytes on
  disk (0543 S8).
- **N4.** The server's own `--descriptor-set` and `--root`: they stay
  relative to the working directory, like any command line.

## Specification

### Paths (amends 0543 S3)

- **S1.** A relative path given in a call (a blob's `path`,
  `descriptor_set`, address_range's `path`) is joined to the server's
  first root before anything else; an absolute path is used as is. The
  roots check (0543 S3) is unchanged. The `FILE@START..END` split tests
  the file's existence against the joined path too.
- **S2.** A path that can't be read fails with the path as given, what it
  was resolved to when relative, and the reason:
  `data/x.bin (relative to the root /work): No such file or directory`.
- **S3.** The descriptions of the path arguments (a blob's `path`,
  `descriptor_set`, address_range's `path`) say that a relative path is
  relative to the server's first root. The tool descriptions don't: they
  keep to 0543 S11's three sentences.

### findings by size and kind (amends 0543 S15, S16)

- **S4.** findings takes `min_len` and `max_len` (bytes of the node's
  payload, what is scored, inclusive), and `kind` (`mismatch` or `tie`).
- **S5.** A node outside `[min_len, max_len]` is not swept: it takes no
  part of `max_nodes`, the cursor skips it, and `omitted` doesn't count
  it. The tool description says that `min_len` is how to spend the
  budget on large nodes.
- **S6.** `kind` keeps only that kind of finding in the answer; `swept`
  still counts every node scored. The description says it does not save
  work.
- **S7.** The selection (field, size) and the kind filter are
  prototools-findings functions, used by the server and by
  `protolens findings`, which gains `--min-len`, `--max-len` and
  `--kind`. The field selection both now repeat moves there with them.

### address_range in batch (amends 0543 S8)

- **S8.** address_range takes either `vaddr` and `len`, as now, or
  `ranges`, an array of `{vaddr, len}` (at most 4,096), not both.
- **S9.** With `ranges`, the ELF file is read once, and the result has a
  `ranges` array in the same order: each element is the single call's
  result, or `{"vaddr", "len", "error"}` for an entry that fails. One
  failing entry does not fail the call. The `note` is given once, at the
  top.
- **S10.** The description (G4), within three sentences: "On disk, a pointer relocated with RELR
  holds its link-time address and converts as it is; a RELA slot is zero,
  its address being the relocation's addend."

### protoscan --inflate's summary

- **S11.** With `--inflate`, protoscan ends by writing to stderr one line
  counting the members read, by kind, and those skipped:
  `protoscan: members read: zip 3, gzip 1, class 0; skipped: 2`. It is
  written when nothing was found too (`members read: none`). Without
  `--inflate`, nothing changes.

## Alternatives considered

- **Keep the working directory and only improve the error (prototools'
  option).** The working directory is the MCP client's choice and
  differs between clients; the root is the one place the server's user
  named. Both failures in run 4 were paths relative to the root.
- **Relative to the root that has the file, trying each.** Ambiguous when
  two roots hold the same relative path; the first root is predictable.
- **A kind filter before scoring.** Impossible: see N2.
- **A cursor for address_range's batch.** 4,096 entries of about 200
  bytes of JSON each go past `--max-result`; the cut (0543 S9) then halves
  the array and says how many it left out, and the agent sends the rest.
  A table of 196 entries fits.

## Test plan

1. `relative_paths_are_from_the_root` (prototools-mcp tests/server.rs):
   the server started in another directory reads a blob, a descriptor
   set and an ELF file by paths relative to its root.
2. The same test: a missing relative path's error names the root.
3. `findings_by_size_and_kind`: on a fixture with a small tie and a large
   node, `min_len` sweeps the large node only and `max_nodes: 1` reaches
   it; `kind: mismatch` drops the tie and leaves `swept` unchanged.
4. `select_nodes` (prototools-findings tests): field and size selection
   and the kind filter, as library functions.
5. `findings_cli` (protolens tests/batch_findings.rs): `--min-len` and
   `--kind` as in 3.
6. `address_range_in_batch`: three entries, one unmapped; two results
   and one error, in order; `vaddr` with `ranges` refused.
7. `inflate_summary` (protoscan tests): the summary line on a zip with a
   member, and `members read: none` on a plain file.

## Measured outcome

All seven tests pass, with the suites they join (prototools-mcp 13,
prototools-findings 3, protoscan 15, protolens' `findings_cli`).
`Finding::json` moved into prototools-findings with the selection: the
server and protolens wrote the same object twice. prototools-findings
gains `serde_json`, already in the lock; nothing locked moved, and
`workspace-hack` is unchanged. Not measured: the effect on an agent's
run, which run 5 is for.
