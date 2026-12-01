<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0514 — each Go input's build info, recorded in its snapshot (format 4)

Status: implemented
Implemented in: 2026-12-01
App: git-seriate, git-seriate-fdp
Refs: docs/specs/0509-pins-in-snapshots.md (S1: the build info read;
        S3: the rule a reader may apply; S4: format 3; S8: what a meeting
        doesn't record; N1: no inferred pin; N4: no Go reading inside
        archives),
      docs/specs/0500-a-snapshot-met-again.md (the meeting),
      docs/specs/0502-extract-on-bytes.md (several inputs, one snapshot:
        each input's label prefixes its origins),
      docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (step 2, the layers and the fill this feeds; S3, the regime card);
      sstic2027 `notes/note-from-fable-2026-12-01-for-oss-go-for-recording-the-build-info.md`
        (the user's go, and what the readers will need)

## Background

0509 reads a Go executable's whole build info (`gobuild::build_info`: the
`path` line, the `mod` line, every `dep` with its `=>` replacement, the
`build` settings), but a snapshot keeps only what each copy's pin needs:
`!evidence {by, module, pin}` per copy with a registrant. The rest is
read and dropped.

Seriate-tuto has measured what the rest is worth (0008 S58, R17,
provisional while R18 checks it), on 1,386 Go executables, median 179
`dep` lines each:
- **Dominance over every `dep` line,** by raw module path, with 0509
  S3's replacements and S6's order: 3,091 pairs right, 0 wrong, 231
  silent, of 3,322. It needs no registrant. So the gzip copies of
  stripped builds, which 0509 N1 leaves without a pin, stop being a gap
  for ordering executables.
- **Averaging alone, without dates:** 0.938 / 0.945 over file versions
  and `dep` lines, against 0.906 / 0.858 over file versions (0008 S50,
  checked in the second cycle). R17 puts the whole path (`dep`-line
  dominance and containment, then averaging) at 0.992 / 0.988; that is
  provisional while R18 checks it.

Both are for later specs (0506 step 2's layers, and averaging as a
fill). This one only records the facts, first, because a store gets
them only from new extractions.

## Goals

- **G1.** Each Go input's build info is recorded in the snapshot made
  from it, as written: nothing resolved, nothing inferred.
- **G2.** A reader can tell "this Go input has no build info" from "this
  snapshot was extracted before 0514", and both from "not a Go input".
- **G3.** Nothing changes for a snapshot without a Go input: its block
  stays in the format it has today.
- **G4.** A tool that doesn't know the new record refuses the block
  rather than dropping it.

## Non-goals

- **N1.** Using the list: dominance, averaging, coverage in the regime
  card. Later specs.
- **N2.** Go executables inside archives. As in 0509 N4, `Go::read` runs
  on an input's own bytes, and a member isn't read.
- **N3.** The `h1:` sums of `dep` lines. They are integrity hashes,
  about 50 bytes each, and nothing would read them.
- **N4.** Re-extracting stores already extracted. Each user decides;
  S6 says what they lack.
- **N5.** The Go release of builds before Go 1.18. Their header points
  to the version string instead of holding it inline, and following the
  pointer means translating a virtual address through the executable's
  sections, which 0492 G2's byte search avoids. Such an entry has no
  `go`, as a build without a header would.

## Specification

- **S1. What is recorded, per Go input:** what its build info says, as
  written, in the order written:
  - `path`: the `path` line, the main package's import path;
  - `main`: the `mod` line's module path and version;
  - `deps`: each `dep` line's module path and version, and its `=>`
    replacement's two fields when it has one, kept apart and not
    resolved. Whether a replacement is a directory is a reader's
    choice, by 0509 S1's rule or another;
  - `build`: each `build` line's key and value, in order: `vcs.revision`
    and `vcs.time` among them when the build has them;
  - `go`: the Go release that built it (`go1.21.4`), from the build
    info's header: the 32-byte header starting `\xff Go buildinf:`, whose
    flags byte says its strings are inline (Go 1.18 on), with the
    version first at offset 32, length-prefixed, before the module
    information. It moves only forward along a line of builds, so a
    later spec may use it as a pin or an item, present even where the
    module list is short. Absent when the header isn't in that form
    (N5).
- **S2. Which inputs get an entry:**
  - **a Go input with build info** (its `pclntab` found, and its
    sentinels): the entry of S1;
  - **a Go input without** (its `pclntab` found, no sentinel: a stripped
    build info): an entry `none`;
  - **an input that isn't Go** (no `pclntab`): no entry.

  So "none" (a Go input without build info) and an entry whose `deps`
  list is empty (a build with no dependencies) are told apart, and both
  from no entry.
- **S3. Keyed by origin,** as 0509's `at` is. The key is empty for a
  snapshot's single input, and in a group (0502) it is the input's
  label, escaped as it prefixes origins. When one input is split into
  several snapshots, each of them records that input's entry.
- **S4. The block: a top-level key `builds`, and format 4.** `builds`
  maps each origin to its entry. The engine (`git-seriate`) carries it
  as an opaque value of strings, lists and maps, round-tripped exactly,
  and never interprets it: what is in it is `git-seriate-fdp`'s, as
  `metadata` is the caller's.
  - A block with `builds` is written as **format 4**; one without, as
    before (3 with pins, else 2 or 1).
  - A format-3 reader reads the keys it knows and ignores the rest
    (`format.rs`, `Block::read`), so it would drop `builds` silently on
    any rewrite. Format 4 makes it refuse the block as newer (G4).
  - Sketch, field names to settle at implementation:

        builds:
          "":
            path: example.com/m/cmd/tool
            main: {path: example.com/m, version: v1.2.3}
            build:
              - [vcs.revision, 0123abcd…]
              - [vcs.time, 2026-01-01T00:00:00Z]
            deps:
              - {path: a/b, version: v1.2.3}
              - {path: e/f, version: v0.0.0-…, replace: {path: ./sdk, version: (devel)}}
- **S5. A meeting doesn't record it,** as 0509 S8 says of pins: a
  snapshot met as the same as its history's is left as it was. The
  command says so, beside S8's line: `build info on N snapshot(s), not
  recorded: …; forget it and extract it again to record them`.
- **S6. What a store lacks.** `settle --stats` says, per lineage settled:
  - how many snapshots record build info;
  - how many have Go copies (a `by: go:` registrant) but no `builds`:
    those were extracted before 0514, or met (S5).

  A Go snapshot with no registered copy (only stripped gzip copies) and
  no `builds` can't be told from one that isn't Go: the count is a lower
  bound, and says so. Extracting again settles it, except for a snapshot
  made from an archive's member: it has no record by design (N2), and
  extracting again won't change that unless the member is extracted
  unpacked. The description of the count says so.

  These reports print counts only, never a recorded value. `build` lines
  can hold `-ldflags` and paths of the build machine. They are recorded
  because they're in the input, but nothing prints them.

## Cost

About 170 `dep` lines of about 60 bytes: some 10 KB of YAML per Go
input, in its snapshot commit's message. On seriate-tuto's bench of
1,386, about 14 MB before git compresses it. Reading costs nothing new:
0509 already reads the whole build info.

## Alternatives considered

- **The list resolved** (directories told, replacements applied).
  Readers may want other rules than 0509 S3's. Fable's point 1: keep it
  as written.
- **The `dep` lines as items in the snapshot's tree.** The sort would
  compare them as files, in containment and interleaving.
- **A field of format 3.** A format-3 reader would drop it silently on
  rewrite (S4).
- **No entry for a Go input without build info.** Then "stripped" and
  "extracted before 0514" look the same, and S6 can't count what a store
  lacks.
- **Go-specific types in the engine's block.** The engine knows no Go
  (0450 G1). An opaque value keeps the block the engine's and the
  content the front end's.

## Test plan

1. `a_go_input_records_its_build_info`: an executable made by hand with
   a build info (0509's builder): the block holds S1's entry, in format
   4, `dep` order kept, a replacement kept as written (`./sdk`,
   `(devel)`).
1a. `the_go_release_is_read_from_an_inline_header`: a header with the
    inline flag gives `go: go1.21.4`; one without (pointers) gives no
    `go`, the rest unchanged.
2. `a_stripped_go_input_records_none`: a `pclntab` without sentinels
   gives `none`.
3. `a_non_go_input_is_as_before`: a C++-like input's block is byte for
   byte what it was before 0514 (format 3 or less).
4. `an_empty_deps_list_is_not_none`.
5. `a_group_keys_each_input_by_its_label`.
6. `a_format_3_reader_refuses_format_4`; a format-4 block read back
   gives the same value, written again byte for byte.
7. `a_meeting_says_build_info_not_recorded` (S5).
8. `settle_stats_counts_what_lacks_build_info` (S6).
9. The existing tests pass unchanged.

## Measured outcome

- **Implemented as specified:**
  - `git-seriate`: `Block::builds`, format 4, written and read back
    exactly; `NewSnapshot::builds` and `Extracted::build`; the
    meeting's `builds_report`; `settle --stats`'s count.
  - `git-seriate-fdp`: `gobuild` keeps the `path` line, every `build`
    line, each replacement as written, and the Go release from an
    inline header; `Go::record` makes the entry; `extract` keys it by
    origin, and gives each framed set its own input's entry.
- **Field names** are as S4's sketch: `path`, `main {path, version}`,
  `go`, `build` (a list of `[key, value]`), `deps` (each `{path,
  version}`, and `replace {path, version}` as written).
- **Tests:** `git-seriate-fdp/tests/pins.rs`, the plan's tests:
  - 1: the entry as written, read back and written again byte for byte;
  - 1a: an inline and a pointer header;
  - 2: `none` for a stripped build info;
  - 3: no entry, and the same format, for a non-Go input;
  - 4: an empty `deps` list, not `none`;
  - 5: `--as-one`, each input's entry under its label;
  - 7: the meeting's line;
  - 8: `settle`'s counts.

  Test 6 is `format.rs`'s: a newer format refused, and the round trip
  of test 1. Two of 0509's tests now expect format 4, since their Go
  inputs record build info. Everything else passes unchanged.
- **Not measured here:** the size on a real store. About 10 KB per Go
  input was the estimate; seriate-tuto will see it on its next
  extraction.
