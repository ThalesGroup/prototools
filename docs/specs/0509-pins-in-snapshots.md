<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0509 — pins in snapshots: each Go copy's registrant, module and pin

Status: implemented
Implemented in: 2026-11-30
App: git-seriate, git-seriate-fdp
Refs: docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (S2 step 1, which this is; G7: strict evidence, abstain where it
        is silent; N2: nothing inferred from contents),
        docs/specs/0494-extract-records-the-evidence.md (S1: the
        registrant per copy, specified, implemented here for Go; S5: the
        block formats),
        docs/specs/0492-extraction-hints-what-an-executable-tells-beyond-its-descriptors.md
        (`proto_init`, the clear copies' registering package),
        docs/specs/0508-hints-read-the-go-descriptor-variables.md
        (`descriptor_vars`, the gzip copies');
      seriate-tuto `docs/specs/0008-lineage-policies.md` (S1 as amended,
        S12, S13, S15, S22: the rules and their measurements, at
        `b446214`, under `analysis/0008/`)

## Background

0506's later steps order manifests by their pins: an executable linking
one distribution at one version. No snapshot holds a pin today:
- 0494 S1 specifies each copy's registrant, but only its origin is
  implemented;
- the tool reads no Go build info;
- `git seriate-fdp hints` names registering packages, but `extract`
  doesn't read the hints.

seriate-tuto reconstructed the pins outside the tool, and measured the
rules that place a copy (0008 S1, S12, S13, S22, on 1,386 executables of
five open-source Go consumers):

- **A clear copy's registering package** (protobuf-go's registry, 75 %
  of all copies): 0492's `proto_init` names it for every one. Resolved
  to a module by the build info's longest prefix, it outranks the copy's
  `go_package`:
  - against vendored `.pb.go` paths, contradictions fall from 425 to 0;
  - against module-cache paths, from 1,464 to 43, the 43 being errors of
    the check, not of the rule.
- **A gzip copy's registering package** (golang/protobuf v1, gogo: a
  quarter of all): 0508's hashed variable pairs it exactly, by its
  name's hash. That works where the symbol table survives: 92.6 % of the
  gzip copies of the 210 executables that kept it, with no disagreement
  with the clear copies' rule. Stripped builds have none.
- **Replacements:** a package matches the build info's left-hand side,
  the module path. The pin is the right-hand side: the replacing module
  at its version, or, for a directory inside the checkout
  (`=> ./sdk`), the main module's revision. These are common: 442 of
  loki's executables, 156 of vault's.
- **Known cases:**
  - a build whose build info lists no modules (GOPATH: vault's, 157
    clear copies);
  - `/vendor/` inside a registering package (3,172 clear copies' and
    1,530 variables' packages);
  - a module whose tags were renumbered, so its versions go down by
    semver while its pseudo-versions' times go up (prometheus: loki's
    22 % of conflicting pairs by version).

## Goals

- **G1.** Each Go copy `extract` finds carries, where the executable's
  bytes say:
  - its registering package;
  - the module that package belongs to;
  - its pin: the distribution and version the build used.
- **G2.** Only evidence that is exact (0506 G7): a copy the evidence is
  silent on gets no registrant, rather than a guess.
- **G3.** Each distribution's versions in an order, Go's (semver,
  pseudo-versions carrying their commit time), for the steps that read
  pins.
- **G4.** No order changes (0506 G6): `settle` doesn't read pins, and a
  history settles as before.

## Non-goals

- **N1. The inferred rules,** seriate-tuto 0008's rules 2 and 4: the
  main module's copies by `go_package` or by a `.pb.go` path under a
  derived checkout root, a `go_package`'s family, propagation within an
  encoding, collisions by elimination. They are inferences from contents
  and paths (0506 N2):
  - rule 2's path form has a precision that can't be measured on the
    bench (seriate-tuto's note of 2026-11-30, section 4);
  - rule 4 is a study's fallback.

  They stay seriate-tuto's, and a copy they would place has no
  registrant here. That includes **every gzip copy of a stripped build**
  (50,147 on the bench: loki's own files, and its, skaffold's and
  terraform-provider-google's dependencies' golang/protobuf v1 and gogo
  copies), which seriate-tuto placed by `go_package` and the build info.
  Their modules were among the pins dominance compared, so a later step
  reading these pins may find fewer common pins per pair than
  seriate-tuto's reconstruction had.
- **N2. A pin the caller gives** (0506 S2 step 1, open; prototools'
  monorepo revision). It stays open, for a spec of its own if a step
  needs it. `order_hint` stays what it is.
- **N3. C++ registrants** (0494's `cpp:<library>`): a C++ build names
  no version (Bazel paths name a repository). Recorded, they would be
  only "this binary".
- **N4. Copies inside a container member** (an executable in a zip):
  the hints and build info read are the input's own bytes, so only the
  input's copies and its gzip members' get a registrant.
- **N5. Mapping a module to a repository** (case folding on hosts that
  fold case, a forge's `owner/repo`). That is the caller's mapping (0506
  G4).
- **N6. Using pins:** ordering by them is 0506 step 2, a spec of its own.

## Specification

- **S1. The build info,** read by `git seriate-fdp` from the input's
  bytes:
  - **finding it:** the module information between Go's two 16-byte
    sentinels (`30 77 af 0c 92 74 08 02 41 e1 c1 07 e6 d6 18 e6` and
    `f9 32 43 31 86 18 20 72 00 82 42 10 41 16 d8 f2`), found by a byte
    search, as 0492 G2: no section table read. It works for every build
    format that embeds it inline. The first start sentinel followed by
    an end sentinel is read, its text split into lines and fields at
    tabs;
  - **what is kept:**
    - `mod <path> <version>`: the main module;
    - `dep <path> <version>`, each with the `=> <path> <version>` or
      `=> <directory>` line after it. A right-hand side is a directory
      by its form, as Go tells one (`.`, `..`, `./…`, `../…`, or an
      absolute path), whatever its version field says: real builds write
      `(devel)` there (*corrected 2026-11-30*, test 13);
    - `build vcs.revision=…` and `vcs.time=…`.

  An input with none (a stripped build info, a GOPATH build, a C++
  executable) has no modules, and its copies get no module or pin
  (S3).
- **S2. A copy's registering package,** from the input's hints (0492's
  `go`):
  - **a clear copy** (its origin has no gzip layer): the package of the
    `proto_init` whose name is the copy's name sanitized as
    protoc-gen-go sanitizes it (`.proto` dropped, every byte but a
    letter or a digit `_`, a leading digit prefixed `_`), when exactly
    one package has it;
  - **a gzip copy** (its origin's last layer is gzip): the package of
    the `descriptor_vars` entry whose suffix is `_` and the first 8
    bytes of SHA-256 of the copy's name in lowercase hex, when exactly
    one package has it.

  Several packages, or none: no registrant. On seriate-tuto's bench the
  sanitized name finds a `proto_init` for all 183,496 clear copies, and
  neither pairing is ever ambiguous; 50,147 gzip copies, in stripped
  builds, find no variable.
- **S3. Its module and pin:**
  - **the module:** the build info's longest module path (the `mod`
    line's, or a `dep`'s left-hand side) equal to the registering
    package, or prefixing it at a `/`. The package is read after its
    last `/vendor/`, if it has one, and recorded raw;
  - **the pin:**
    - the module's `dep` version: `<module>@<version>`;
    - replaced by a module: the right-hand side, `<path>@<version>`;
    - replaced by a directory inside the checkout (`./…`) or the main
      module itself: the main module at its revision,
      `<main>@<vcs.revision>`, when the build info has one; else at the
      `mod` line's version, when it isn't `(devel)` (a build from a
      tagged module); else no pin. On seriate-tuto's bench, of the 1,330
      executables with a `mod` line, 1,003 have a revision (Go 1.18 and
      later), and 1,055 have the version `(devel)`, which orders nothing.

    A directory outside the checkout (`../…`, an absolute path) gives no
    pin. The bench has none: 2,807 replacements by a module and 865 by a
    directory inside the checkout, counted per module and executable.
- **S4. Recorded** as 0494 S1's tagged map, the copy's path's leaf in
  `contents`:

      api.proto: !evidence {at: 88..4210, by: "go:cloud.google.com/go/pubsub/apiv1/pubsubpb",
                            module: cloud.google.com/go/pubsub, pin: cloud.google.com/go/pubsub@v1.33.0}

  - `at` is the origin as today. `by`, `module` and `pin` are each
    present only when known: a copy with a registrant and no build info
    has `by` alone.
  - A copy with nothing beyond its origin keeps the plain string, so a
    snapshot without pins is written as before.
- **S5. Format 3:** a block with a tagged map in `contents` is format 3
  (amending 0494 S5, which gave format 2 the string leaves). A reader
  takes formats 1 to 3. A build knowing format 2 refuses a format-3
  block as newer ("upgrade it"), not as malformed. A block with no
  tagged map is written in format 1 or 2, byte for byte as before.
- **S6. The order of versions** (G3), a library function comparing two
  versions of one Go distribution:
  - semver precedence, a pseudo-version
    (`vX.Y.Z-[pre.]yyyymmddhhmmss-<12 hex>`) being the pre-release it is;
  - `+incompatible` ignored;
  - a revision (`<main>@<vcs.revision>`) compared with nothing, because
    its order needs the commit graph or the time.

  Two pseudo-versions on the same base compare by their time, as semver
  orders them. Nothing calls it yet but its tests (N6).
- **S7. `extract` reads the hints only when it finds Go:** for a C++
  executable or a set, the snapshot is as before. Gzip copies need
  `--inflate` (spec 0480), as today; without it, they aren't found.

- **S8. Pins not recorded are said** (*added 2026-11-30, after
  prototools' run*). A snapshot met as the same as its history's (spec
  0500) is left as it was, so pins it carries that its history commit
  doesn't hold are not recorded. The command prints, on standard error,
  beside the labels' line:

      pins on N snapshot(s), not recorded: each was met as the same as its history's
      (spec 0509 S8); forget it and extract it again to record them

  `--verbose` lists each snapshot with its pins' count. Nothing else
  changes: the meeting still decides, and the evidence doesn't count in
  it.
- **S9. One pass for the descriptor variables** (*added 2026-11-30*).
  0508's search split the whole file at NUL and checked every piece,
  which was most of the Go reading's cost. It now finds `.fileDescriptor`
  with a substring search at memory speed (`memchr::memmem`) and reads
  only the piece around each match, out to the NULs on either side: the
  same pieces a whole-file split gives, within 64 KiB of the match on
  each side. A longer piece isn't a symbol name.
- **S10. The two other searches at memory speed** (*added 2026-11-30,
  after prototools' run at `783b30f4`*). The Go reading also looks for
  the `pclntab`'s magic and for the build info's start sentinel, each by
  comparing a window at every byte, about 5× slower than a memory-speed
  pass. Where they find nothing, the window runs to the end of the
  file: the `pclntab` on every input that isn't Go, the sentinel on
  every Go build without a build info. Both now search with
  `memchr::memmem`:
  - the `pclntab`, for the magic's fixed bytes `ff ff ff 00 00`, each
    match then checked by the byte before it (`fb`, `fa`, `f0` or `f1`)
    and by the header's checks, as before;
  - the build info, for its start sentinel, then its end sentinel after
    it.

  The output is the same: the same first valid `pclntab`, the same
  sentinels.

## Alternatives considered

- **`go_package` as the copy's module.** It is what the file's author
  wrote; the registering code is what the build did, and where they
  disagree the latter was right on every case checked (Background). It
  is never a registrant here.
- **seriate-tuto's whole placement, rules 2 and 4 included,** which
  places more copies. Ruled out by G2: those rules are inferences, one
  of them unmeasurable on the bench (N1). A copy without a registrant is
  a fact the next steps can count (0506 S3's card); a wrong registrant
  is not.
- **The tagged map in format 2.** A build knowing format 2 would read
  it as a malformed directory, not as a newer block. Hence format 3.
- **Reading `.go.buildinfo` by its section.** That needs ELF, Mach-O
  and PE parsing, and the inline sentinels make it unnecessary.

## Test plan

On bytes made by hand (0492's and 0508's `pclntab` builder, plus a
build info between its sentinels), through `extract`:

1. `a_clear_copy_gets_its_registrant_module_and_pin`: a `proto_init`
   and a `dep` give `by`, `module` and `pin`.
2. `a_gzip_copy_gets_its_registrant_by_its_names_hash`: a gzip member
   and a hashed `descriptor_vars` entry. A wrong hash gives none.
3. `the_longest_module_wins`: modules `a/b` and `a/b/c`, package
   `a/b/c/d`, give `a/b/c`.
4. `a_vendored_package_resolves_after_vendor`: `x/vendor/a/b/c` resolves
   to module `a/b`, with `by` recorded raw.
5. `a_replacement_pins_its_right_hand_side`: `=> other/mod v1.2.3` gives
   `other/mod@v1.2.3`; `=> ./sdk` gives `<main>@<vcs.revision>`;
   `=> ../elsewhere` gives no pin.
5a. `the_main_modules_pin`: its revision; with none, the `mod` line's
   tagged version; `(devel)` and no revision give no pin.
6. `no_build_info_gives_by_alone`.
7. `two_packages_give_no_registrant`: an ambiguous sanitized name, or an
   ambiguous hash.
8. `a_snapshot_without_pins_is_as_before`: a C++ input's commit is
   byte for byte the same as before this spec.
9. `format_3_is_refused_as_newer_by_a_format_2_reader`; a format-3
   block read back gives the same evidence.
10. `settle_ignores_pins`: two histories of the same snapshots, with and
    without pins, settle to the same order.
11. `versions_order_as_go_orders_them`: semver, pre-releases,
    pseudo-versions on one base by time, `+incompatible`. Also the
    renumbered-tags case: `v1.8.2-0.20200101…` against `v0.39.1` is
    newer by semver, though older in time.
12. `the_registering_package_outranks_go_package`: a clear copy whose
    `go_package` names `google.golang.org/genproto/…` and whose
    `proto_init` is `cloud.google.com/go/iam/apiv1/iampb` records the
    latter as `by` and its module as `module` (seriate-tuto's 425
    copies).
12a. `the_pclntab_is_found_by_its_fixed_bytes` (S10): a magic at the
    file's first byte; the fixed bytes with no byte before them;
    near-misses (the fixed bytes after another byte, an implausible
    header) before a valid one, whose tables are given; a 1.2 magic
    ending the file, with and without its two header bytes; and a file
    with none. `the_build_info_is_read_by_its_sentinels` also covers a
    start sentinel without an end, an end only before the start, and two
    blocks, of which the first is read.
13. On a real corpus, run by seriate-tuto: its placement by rules 1 and
    3 (the registering package, clear and gzip, and the replacements)
    reproduced from the snapshots' `by`, `module` and `pin`, copy for
    copy.

## Measured outcome

- **Tests 1 to 12 pass:**
  - tests 3 to 5a and 11 are unit tests of `git-seriate-fdp/src/gobuild.rs`;
  - test 9 is in `git-seriate/src/format.rs`;
  - the others are in `git-seriate-fdp/tests/pins.rs`, on executables
    made by hand.

  Test 13, seriate-tuto's placement reproduced copy for copy, is
  seriate-tuto's to run.
- **What these pins cost the ordering of executables,** measured by
  seriate-tuto outside the tool before implementation (0008 S27,
  `analysis/0008/pins_0509.py`), restricting its pins to what 0509
  records, two stages, ±30 days, twenty draws:

  | | primary | control (ancestry) |
  |---|---:|---:|
  | dates alone | 0.8889 | 0.8897 |
  | seriate-tuto's reconstructed pins | 0.9875 | 0.9719 |
  | 0509's pins | **0.9816** | **0.9577** |

  The cost is 0.006 on the primary and 0.014 on the control, from fewer
  pins: 13.2 comparable pins per executable against 17.2, 109
  executables with none against 56, 94.9 % of pairs sharing one against
  98.5 %. The gzip copies of stripped builds (N1) and packages that
  resolve to no module are the two sources. Step 2 can expect about
  0.98 from these pins on that bench.
- **The cost on a downstream's corpus** (prototools, 38 executables,
  10.36 GB, at `f0ffd910`, before S9), extraction's wall time, the
  better of two runs:

  | | size | before 0509 | 0509 | change |
  |---|---:|---:|---:|---:|
  | Go (5) | 0.92 GB | 4.2 s | 6.1 s | +44 % |
  | C++ only (24) | 7.98 GB | 30.4 s | 30.8 s | +1 % |
  | neither (9) | 1.46 GB | 9.3 s | 9.4 s | 0 % |

  Profiled here on 459 MB of a Go executable's bytes repeated (read,
  never run), the Go reading took 0.754 s, 0.745 s of it the hints,
  almost all the descriptor variables' whole-file split. With S9 it
  takes 0.088 s, with the hints at 0.074 s. That leaves one extra pass
  over a Go input at memory speed; fusing it into fdp-scan's own pass
  would remove it, at a cost not worth paying.

  That profile repeated one binary, so its `pclntab` and its build info
  were found within the first copy. Prototools' rerun at `783b30f4`
  (CPU time, the fastest of three rounds) still found Go at +20 % and C++
  at +9 %, about 0.25 s on each of its two large Go builds, which have
  no build info. Profiled here, the best of five, on files read and
  never run, the two byte-by-byte searches (S10) explained it: where
  they find nothing, they cost about 5× a memory-speed pass. With S10:

  | input | memory-speed pass | Go reading before S10 | with S10 |
  |---|---:|---:|---:|
  | a Go build, 337 MB, with a build info | 0.042 s | 0.087 s | 0.071 s |
  | a C++ executable, 107 MB | 0.012 s | 0.073 s | 0.013 s |
  | a C++ library, 188 MB | 0.024 s | 0.131 s | 0.026 s |

  The build info's search, on an input without one, went from 0.077 s
  to 0.012 s on 107 MB. On 18 inputs (Go and C++ executables, and
  archives), both searches give the same positions as before S10, every
  `pclntab` candidate and every sentinel.

  Prototools' rerun at `57038ed3`, the same way (CPU time, the fastest
  of three rounds, against `ff582c8e`):

  | kind | size | `ff582c8e` | `57038ed3` | change |
  |---|---:|---:|---:|---:|
  | Go (5) | 0.92 GB | 3.2 s | 3.5 s | +10 % |
  | C++ only (24) | 7.98 GB | 24.3 s | 25.6 s | +5 % |
  | neither (9) | 1.46 GB | 7.0 s | 7.0 s | +1 % |

  Each Go input's extra CPU fell from +0.25 s at `783b30f4` to +0.11 s
  and +0.12 s on the two large ones, and +0.03 to +0.04 s on the three
  of 71 MB. That is about 0.4 ms per MB, three memory-speed passes. What
  remains is the Go reading's own work: one pass for the descriptor
  variables (S9), one for a build info these builds don't have, and the
  function table's names. It is accepted: one search for all three
  markers would save about a pass and a half. Half of C++'s +5 % is one
  369 MB executable whose rounds land on two levels; without it, +2.6 %.
  That is one memory-speed pass per input, finding no function table,
  within what that machine resolves.
- **What it records on that corpus:** 9,888 of its Go executables'
  11,916 copies get `by`, and none gets `module` or `pin`, since none of
  the 5 has a build info. Its C++ executables get nothing (N3). Its
  snapshots' trees are unchanged, and 5 blocks become format 3.
- **Test 13** (seriate-tuto 0008 S28, at `783b30f4`, the bench of 1,386
  snapshots extracted afresh): against seriate-tuto's reconstruction,
  copy for copy, 0 differences on `by` (193,920 the same), `module`
  (189,385) and a dependency's `pin` (186,623).

  For the main module's pin, 997 are the release tag's commit, and 12
  others the build info's own revision. 940 have none, being `(devel)`
  without a revision. **813 differed, one defect:** a directory
  replacement written `=> ./sdk (devel)` was read as a module `./sdk` at
  `(devel)`, because the parser told a directory by an empty version
  field. It is now told by its form (S1), with the real line in the
  tests.

  Rerun at `21b935ef` (seriate-tuto 0008 S28, extracted afresh, 1,386
  snapshots): **0 differences** on `by`, `module` and a dependency's
  `pin`, with the same counts as above. For the main module's pin:
  - 1,648 are the release tag's commit, 9 a parent of it, and 3 outside
    its history (the same 12 build revisions);
  - 1,102 have none, being `(devel)` without a revision;
  - none differs.

  Vault's 813 directory-replacement copies now pin the main module: 651
  at the tag's commit, and 162 have no pin (builds without a revision).

  The same run reproduced 0508's counts on S9's search, 1,118 of 1,118
  executables identical to `66c84526`'s.
- **Two copies of one path's bytes with different registrants** leave
  the path with none (`store::place_items`), as two packages for one
  name do (S2): the evidence is then not exact.
