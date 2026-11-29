<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0506 — git seriate's purpose: reconstructing the sources

Status: draft
App: git-seriate, git-seriate-fdp, seriation
Refs: docs/specs/0451-seriation-the-sort-as-a-library.md (the sort this
        re-aims: build times as the starting order, contents refining
        it), docs/specs/0492-extraction-hints-what-an-executable-tells-beyond-its-descriptors.md
        (who registers each `.proto`: the Go package, the `.pb.go` paths
        naming `module@version`), docs/specs/0494-extract-records-the-evidence.md
        (S1: the registrant recorded per copy; specified, not yet
        implemented), docs/specs/0495-extract-makes-atomic-snapshots.md
        (N4: the split by registrant, deferred until 0494 records it),
        docs/specs/0499-lineages-a-producer-s-snapshots-sorted-apart.md
        (a lineage per producer, stated by the caller, a branch each;
        N1: none inferred from contents);
      seriate-tuto `docs/specs/0008-lineage-policies.md` (G2, G2b, S5 to
        S12: the measurements, dated in the table at the end; scripts
        and logs under `analysis/0008/`)

This spec states what git seriate is for, and the order in which it gets
there. It changes no code. Each step in S2 is a spec of its own, written
once measured. The text keeps only the numbers a goal rests on; the
others are in one dated table, Measurements, at the end.

## Background

**The purpose.** Help a user make sense of the `.proto` files extracted
from executables. Ideally, reconstruct the organization and the commit
histories of the source repositories the vendors used, up to the
repositories' names and their include roots.

**Today** the sort orders *snapshots*, roughly one per executable, into
one line per lineage, build time giving the starting order and contents
refining it (0451). A lineage is one producer's output (0499). Nothing
knows of a source, of its states, or of the lines of development it was
maintained in.

**Measured** in seriate-tuto (five open-source Go consumers, 1,386
executables over seven years):

- **An executable is not one state of one source.** 63 % of them link
  googleapis at several states (a median of 5), because one repository
  is distributed as many Go modules, each pinned at its own commit. An
  executable is a manifest of the states it links, like a lock file.
- **Build time orders the sources only within a line of development.**
  Along a consumer's releases in build order, 37 % of the dependency
  state changes go back; within one line, 1.6 %. Maintained lines
  interleave: a 1.7.x patch built after 1.9.1 links older everything.
- **Pins order what dates cannot.** On the pairs of releases whose order
  is known, with build dates blurred by ±30 days: dates alone order
  0.889 of the pairs the noise can confuse, the sort 0.905, and the
  *dominance of pins* (by the versions' order) with dates deciding only
  what it leaves open 0.988. With no dates, dominance alone decides
  94.2 % of those pairs, 0.5 % of them wrongly.
- **The sort loses to the dates** where two releases link the same
  dependency states and only the consumer's own files differ (0.725
  against 0.846), though those files point the right way wherever one's
  contents are contained in the other's.
- **Copies are a fact of the world.** gogo's copies of googleapis' files
  equal the official ones once `go_package` is cleared, and one file
  path is held by several repositories (copied, vendored, or moved). A
  partition of paths into sources is not the truth. The truth is each
  repository's files, plus relations between repositories.

**What is missing for any of this:** the pins. 0494 S1 specifies each
copy's registrant (`module: <module>@<version>` where the build info or
a `.pb.go` path resolves it), but only its origins are implemented. Today
`git seriate-fdp hints` prints registrants, and no snapshot holds them.

## Goals

- **G1. Sources, up to renaming:** for each source the tool can tell
  apart, its tree of names (the files' names under its include root),
  their successive states, and its *lines* of development as git
  branches. The repository's own directories are recovered only where
  the evidence shows them (Go's source paths).
- **G2. Manifests:** for each executable, the states it links, one per
  source; the executable placed among its consumer's releases.
- **G3. Relations between sources, reported, not decided:** *derived
  from* (a copy of another's files, at a state of it) and *moved to*
  (files whose history continues in another source).
- **G4. The tool reconstructs what the evidence links; the caller joins
  what nothing links,** and names things. One real repository may come
  out as several reconstructed sources when nothing in the executables
  links its parts; a mapping supplied by the caller joins them.
- **G5. Generic:** knowledge of languages, their packaging and formats
  (Go's build info and module versions, Bazel's paths, protobuf's rule
  that a file's name is its path under protoc's include root, not its
  path in the repository) is allowed. Nothing names a vendor, a
  repository or a product.
- **G6. Never worse, per lineage's branch: a test on known corpora, not
  a guarantee.** The settling algorithm will be replaced (S2 step 2).
  On every corpus with a known order (seriate-tuto's, scored as its 0008
  G2b scores order; a downstream's, such as a revision order), per
  lineage's branch, a new default:
  1. never contradicts strict evidence: versions, dominance, containment
     where it is directed, and the dates where the caller declares them
     trusted, except as the two rules below decide:
     - **precedence, when two kinds disagree,** depends on what is
       ordered. For executables, trusted build dates outrank dominance:
       a consumer may downgrade a dependency, a true event, and
       dominance is wrong on 0.2 to 0.5 % of pairs on seriate-tuto's
       bench. For a source's states, the versions' order comes first;
     - **a cycle is broken by a stated rule:** dominance compares two
       manifests on the pins they share, so it isn't transitive, and
       strict evidence can form a cycle (X before Y, Y before Z, Z
       before X). The precedence above decides first, then the weakest
       edge is dropped, its measure defined in step 2's spec.

     Each disagreement and each broken cycle is reported: it is a
     downgrade or a dating error, and the user wants to know of both;
  2. orders at least as many of the related pairs rightly as today's
     sort, on a primary measure fixed before measuring;
  3. where trusted dates agree with the known order everywhere, gives
     an order compatible with the dates on every branch. This follows
     from 1, since trusted dates are strict evidence. Dates can tie
     (many executables of one build share a revision), and the order
     within a tie is the other evidence's, or the fill's.

  The unit is the lineage's branch, because a branch is what a user reads
  and what a downstream relies on; a history's other lineages are other
  producers. The tolerance (over how many draws, or within how many
  pairs) is fixed in step 2's spec before anything is measured. Results
  are also reported per release stream where streams are known, since a
  test per stream can fail where the test per branch passes. Rollout: the new algorithm behind a setting until
  1 to 3 hold on both corpora, then the default, today's sort kept
  behind a setting for one release. Byte for byte survives as a test of
  that setting, not of the default.
- **G7. Order by strict evidence, and abstain where it is silent.**
  Versions, dominance and containment are each almost never wrong and
  often silent; the sort's losses are where it answers without evidence.
  Undecided is not parallel, and silence never makes a parallel line:
  - **parallel lines** only on evidence of two lines: a conflict of pins
    (newer at one common pin, older at another) or a revision's ancestry.
    Two manifests dominance doesn't compare are undecided, not parallel.
    An irreducible straddle is a candidate branch point, reported, not a
    decision. Laying the lines out is step 4's question;
  - **undecided within a line:** a branch still needs an order, so the
    gap is filled (by the dates, even uncertain, else the search, else a
    stable rule), and each placement says how it was decided (evidence,
    dates or search) in the history itself, so that whoever reads the
    store sees which part of a history is known and which is a guess.
    Coverage is the share of placements made by evidence.

## Non-goals

- **N1. Naming sources.** The names are not in the executables; the
  caller supplies them.
- **N2. A lineage, a split or a merge inferred from contents.** 0499 N1
  and 0495 G4 stand: inferences from contents (a copy, a move, a
  producer) are `advise`'s reports, which the caller confirms. 0499's
  lineage keeps its meaning, one producer's output: a source's line (S1)
  is a different thing, and doesn't replace it.
- **N3. A table of upstreams in the tool** (which Go modules are one
  repository's): that is one vendor's way of publishing. Protobuf's name
  rule joins what moved; the caller's mapping (G4) joins the rest.
- **N4. Bounded displacement** as a fix for the sort's losses: three
  quarters of the sort's misplacements are within 60 days of the
  executable's date, inside the dates' noise. Not refuted; not proposed.
- **N5. Any step's design here.** S2 orders the steps and says what each
  must show; each is specified on its own, once measured. In particular,
  how a placement records how it was decided is step 2's to choose,
  within G7's rule that the history itself carries it: a trailer in each
  commit's message is the candidate, since a branch's log otherwise
  can't tell a placement by evidence from a guess, and `advise`'s report
  alone is lost to whoever reads the store.

## Specification

- **S1. Terms.**
  - **pin:** an executable linking one distribution at one version: 0494
    S1's registrant at a version;
  - **distribution:** what a version is installed of (a Go module path, a
    Bazel external repository, a jar, a wheel);
  - **source:** a group of files authored together (a repository, up to
    its name and include root); **state:** one commit of it;
    **observed state:** the set of states that agree on the files the
    executables show, an interval within a line when no file shown goes
    back;
  - **line:** a source's line of development (a release branch, `1.7.x`);
  - **manifest:** an executable's pins, and the states they give;
  - **release stream:** one consumer's releases. The tool doesn't know
    streams: a lineage is a producer, and one lineage may hold several
    consumers. Where a step needs streams, its spec says how the caller
    states them;
  - **dominance:** X is dominated by Y when they pin at least one
    distribution in common and, at each, X's version is no newer than
    Y's; strictly, when newer at one. Not transitive (G6, 1);
  - **lineage:** 0499's, unchanged.
- **S2. The steps, in order,** each adding strict evidence (G7):
  1. **Pins in snapshots:** 0494 S1's registrants recorded, and for each
     distribution, the order of its versions (Go: semver, a
     pseudo-version a pre-release carrying its commit time). That
     step's spec settles:
     - **renumbered tags,** a known case with its test: a module whose
       version goes down while its pseudo-version timestamps go up (S3's
       conflicts show it);
     - **replacements:** where Go's build info has a `=>`, the pin is
       its right-hand side; a replacement by a directory inside the
       checkout has the main module's revision as its pin. They are
       common (Measurements);
     - **what places a copy:** 0494's registrant, the package or path of
       the Go code that registers it, never the copy's `go_package`.
       `go_package` is what the file's author wrote, the registering code
       is what the build did, and where they disagree the latter is
       right (Measurements); a disagreement is reported, not acted on.
       The pairing of a copy with its code must be by more than a file's
       stem, which pairs falsely: 0492's `proto_init` gives such a
       pairing for a clear copy (protobuf-go's registry). For a gzip copy
       (golang/protobuf v1, gogo) 0492 names almost no registering
       package today; a candidate, to verify, is the package-level
       variable such generators register a file from
       (`<package>.fileDescriptor_<hash>`), whose name survives where the
       executable keeps its symbol table. The spec cites seriate-tuto's
       0008 S12 once it is settled;
     - **a pin with no version in the dependencies' sense:** the main
       module's revision, from the bytes (Go since 1.18 records
       `vcs.revision` and `vcs.time`, the main module itself showing as
       `(devel)`; a revision says by itself whether two states are the
       same, and their order needs the commit graph or the time); and a
       pin the caller gives where the bytes are silent, as `order_hint`
       is given today: a release's tag, or the version of a C++ build's
       packaging (Bazel paths name a dependency's repository, never its
       version). A downstream that builds everything from one
       repository, one revision per build, has one such pin per
       snapshot: one distribution, dominance the revision order.
  2. **A settling algorithm in layers of evidence,** replacing today's
     sort (G6's rollout):
     - layers, each strict and each able to abstain: the versions'
       order and the dominance of pins (this orders manifests, G2),
       containment of contents where it is directed, and the dates
       where the caller declares them trusted, which for executables
       come before dominance (G6, 1). Each layer can be switched off,
       so that its gain is measured on its own;
     - G6's precedence and cycle rule, with the weakest edge's measure;
     - a fill rule for what the layers leave (G7): the dates, even
       uncertain, then the search, then a stable rule; each placement
       saying which decided it. For a source without dates the fill is
       where the loss is, whatever fills it, so the fill is the layer
       made easiest to replace, and the gain there is to come from more
       evidence, not a better search.

     **The starting order.** Today, with no dates (one build time for
     all), the search stays near the order it starts from, and that order
     is the snapshots' identities' byte order, the history's commits and
     the new snapshots alike: the sort loads its snapshots in that order
     whatever order they are passed in (`SortState::load`), and phase 1's
     sort by build time is stable. A user's result there is partly the
     order of their snapshots' names (Measurements). `order_hint` doesn't help
     today: `settle` runs the sort with phase 2, the order hints, off.
     A starting order the caller gives, and whether the search keeps it
     where contents say nothing, is part of this step's spec.

     Dominance assumes that dependencies move together and forward,
     which S3's conflicts check. Measured before its spec, in
     seriate-tuto: dominance with the dates' window, and across
     consumers within one lineage, cycles included, since in a
     downstream history one lineage commonly holds several consumers
     (done: across consumers costs almost nothing, the window nothing
     measurable, and no cycle occurred; Measurements);
     and the guarded orders (0008 S11), linear extensions of the strict
     relation whose free choices are made by today's ranks, by the
     dates, or by fewest straddles, which bound what the fill rule can
     give.
  3. **The split by registrant** (0495 N4), a snapshot per pin, scored on
     each source's states.
  4. **A source's lines as branches,** its states ordered by versions
     where the packaging gives them, and by content where it doesn't.
     Content is right where it speaks, and silent on many of the pairs,
     so its coverage is reported beside the order.

     Part of the step, a late *anti-straddling* stage: evidence of
     adjacency, not of direction; per source; never overriding strict
     evidence, choosing only among the orders it leaves; a straddle it
     cannot remove reported as a candidate branch point (G7). An absence
     between two holders stays unknown, not evidence of adjacency. Its
     premise is S3's straddle share, which is small on both corpora
     measured (Measurements).

     The layout is that step's to decide: a ref can't also be a
     directory of refs, so `<history>/<lineage>` can't hold lines
     beneath it as it stands (0499 S2).
  5. **Relations between sources** (G3) as `advise` reports: copy (every
     content of one seen in the other, and never earlier there), move
     (succession), fork; identical contents a tie.
  6. **Across branches, content or build time:** content, by the
     purpose; how, within G6, is part of steps 2 to 4.
- **S3. The regime card:** numbers any corpus can compute without showing
  its contents, so a downstream can judge whether a step transfers to
  it, and return counts and shares only:
  - the share of snapshots with pins (0 on any history until step 1);
  - over pairs within one release stream, as the downstream defines its
    streams: no common pin; equal at every common pin; conflicts (newer
    at one common pin, older at another), also per distribution;
  - the width of dominance per stream: the fewest chains covering the
    transitive closure of strict dominance. A closure with a cycle is
    reported as such, with the number of snapshots in cycles, and the
    width is computed once G6's rule has broken them;
  - the share of executables holding one source at several states;
  - the share of files that could straddle (at three positions or more
    in the known order) and do, as `docs/seriation/scores.md` counts a
    straddle. A downstream has computed it without showing anything,
    and step 4 rests on it.

  The identity of a content is its encoded descriptor, never a rendering
  of it. So files are compared by their encoded bytes, never by the
  blobs in the store: snapshots written by different extractors, or with
  different schemas, render the same bytes differently (an option field
  by its name, or as an unknown field). A lineage's branch is
  consistent, `settle` re-rendering every item with its own kit;
  `refs/seriate/snapshots/` is not.
- **S4. What each step's spec shows** before it is implemented: G6's
  three criteria on seriate-tuto's corpus and the downstream's; its
  gain, measured as seriate-tuto 0008 G2b scores order; and the regime
  card's numbers it relies on.

## Alternatives considered

- **Build time as the truth across branches.** Rejected by the purpose:
  a patch on an old line built later is not a later state of anything.
- **One key for a file's identity and for a snapshot's membership.** The
  pin is the right key for membership and the wrong one for identity: a
  file continues under a new module when a repository is repackaged
  (genproto's split in 2023). Two keys, then: the descriptor's name for
  identity, the pin for membership.
- **Sources as components of shared paths.** This glues copiers to
  authors: one component spans 14 repositories on seriate-tuto's corpus.
  A copy is a relation between sources (G3), not membership.
- **0499's lineages re-aimed at a source's lines.** A lineage is what the
  caller knows of a producer, stated, never inferred (0499 G2, N1); a
  line is a source's structure, read from versions and contents. Folding
  one into the other would either have the tool state lineages or the
  caller state lines.
- **A lineage per registry, inferred from the copy's encoding** (clear
  against gzip in Go). This cuts googleapis' own history where its
  generator changed. A registry hint would be structural: 0492 already
  reads the init function's package, and the `RegisterFile` call target
  would be new. Not proposed until lineages by registry are shown to be
  needed.
- **Numbers quoted where they are used.** They move as the measurements
  are redone, and a purpose spec edited whenever one moves drifts. The
  text keeps what a goal rests on; the rest is in Measurements, dated.

## Test plan

Each step's spec carries its tests. For this one: the regime card's
numbers on seriate-tuto's corpus, reproduced by its scripts (S3).

## Measurements

As of 2026-11-29. seriate-tuto at `df46f36`, with the placement in force
there (before its 0008 S12), unless the row says otherwise (0008 S12's
rows: `05489a8`, measured against that placement, which is unchanged); scripts under
seriate-tuto's `analysis/0008/`. The downstream's rows are counts it
returned, on its own store. A row is replaced when it is measured again,
never appended to.

| What | Value | Where |
|---|---|---|
| Executables linking googleapis at several states | 63 %; a median of 5 states, up to 9, a median of 91 days apart | 0008 |
| Dependency state changes going back, build order | 37 % across lines; 1.6 % within one line | 0008 |
| Pairs ordered, dates ±30 days (dates / sort / dominance then dates) | 0.889 / 0.905 / 0.988; pins by commit time instead: 0.983 | `two_stage_checks.py` |
| The same, dates ±90 days | 0.675 / – / 0.977 | `two_stage_checks.py` |
| Dominance alone, no dates | 94.2 % of pairs decided: 93.7 % rightly, 0.5 % wrongly | `two_stage_checks.py` |
| Dominance against trusted dates, executables | wrong on 0.2 to 0.5 % of pairs | 0008 |
| Equal pins, only own files differ (sort / dates) | 0.725 / 0.846; misplacements within 60 days of the date: three quarters | 0008 |
| Own files as a third kind of evidence | equal-pin pairs 0.846 → 0.900; all pairs 0.988 → 0.989, higher on 20 seeds of 20 | `evidence_together.py` |
| A consumer's own source alone, no dates: the strict relation | orders 0.507 of the pairs of states, at 0.999 precision; no search, so no starting order | `own_states.py` |
| The same, today's sort, the identities salted (four orders) | all streams 0.773, 0.815, 0.812, 0.821; loki-canary 0.524, 0.798, 0.579, 0.627; against 0.725 in the flat mixture (single draw) | `own-states-salt*.log` |
| Two stages, one lineage of five consumers, ±30 days, twenty draws (per consumer / all, no window / all, 60-day window) | primary 0.9875 / 0.9850 / 0.9859; control (ancestry only) 0.9719 / 0.9731 / 0.9732 | `across_consumers.py` (0008 S20, `003b414`) |
| Cycles in strict dominance across consumers | none, over 308,084 related pairs (63,916 and 244,168 in the two halves) | `across_consumers.py` |
| Guarded orders, executables (filled by dates / by today's ranks / today's sort) | 0.989 / 0.986 / 0.905 | `guarded_orders.py` |
| Guarded order, a consumer's own source | single draws, to be restated over twenty starting orders | `guarded_orders.py` |
| Straddle share, per source, true order within a line | 0.3 % (19 % with absence counted as a content) | `straddle_premise.py` |
| Straddle share, flat store, lineage's branch rendering | 1.3 % and 1.0 % for the two halves | `straddle_count.py --branch` |
| Straddle share, downstream, revision order, `default` | 13 of 17,036 files (0.3 % of those at three revisions or more); absence counted: meaningless there, many executables sharing a revision | downstream |
| Today's sort against the downstream's revisions | 0 contradictions in 541 pairs | downstream |
| Replacements by a directory under the checkout (`=>`) | loki's `./pkg/push` in 442 executables; vault's `./api` and `./sdk` in 156 | 0008 S12 |
| The registering package (`proto_init`), clear copies | 183,496 copies (75 % of all), every one named; as the placement rule, 2,898 copies move (441 of them well-known types); against vendored `.pb.go` paths 425 contradictions → 0; against module-cache paths 1,464 → 43; 1,584 of 1,584 agree with the main module's rules | 0008 S12, candidate |
| The registering package, gzip copies | 60,572 copies (a quarter of all), 53,916 with none named | 0008 S12 |
| A copy paired with its code by a file's stem | 595 false pairings | 0008 S12 |
