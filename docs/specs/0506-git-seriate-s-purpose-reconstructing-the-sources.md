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
        S10: the measurements below; scripts and logs under
        `analysis/0008/`, committed in seriate-tuto at `e733348` and
        `df46f36`)

This spec states what git seriate is for, and the order in which it gets
there. It changes no code. Each step in S2 is a spec of its own, written
once measured.

## Background

**The purpose.** Help a user make sense of the `.proto` files extracted
from executables. Ideally, reconstruct the organization and the commit
histories of the source repositories the vendors used, up to the
repositories' names.

**Today** the sort orders *snapshots*, roughly one per executable, into
one line per lineage, build time giving the starting order and contents
refining it (0451). A lineage is one producer's output (0499). Nothing
knows of a source, of its states, or of the lines of development it was
maintained in.

**Measured** in seriate-tuto (five open-source Go consumers, 1,386
executables over seven years; the binary from corpus-lab before this
spec):

- **An executable is not one state of one source.** 63 % of them link
  googleapis at several states (a median of 5, up to 9, a median of 91
  days apart), because one repository is distributed as many Go modules,
  each pinned at its own commit. An executable is a manifest of the
  states it links, like a lock file.
- **Build time orders the sources only within a line of development.**
  Along a consumer's releases in build order, 37 % of the dependency
  state changes go back; within one line, 1.6 %. Maintained lines
  interleave: a 1.7.x patch built after 1.9.1 links older everything.
- **Pins order what dates cannot.** On the pairs of releases whose order
  is known (by their commits' ancestry, or one released before the
  other's base existed), with build dates blurred by ±30 days over
  twenty draws: dates alone order 0.889 of the pairs the noise can
  confuse, the sort 0.905, and the *dominance of pins* (by the versions'
  order, as the build info gives them) with dates deciding only what it
  leaves open 0.988. With ±90 days: 0.675 against 0.977. With no dates,
  dominance alone decides 94.2 % of those pairs: 93.7 % rightly, 0.5 %
  wrongly. Ordering the pins by their commit times instead gives 0.983
  at ±30 days (`analysis/0008/two_stage_checks.py`). This was measured
  within one consumer's releases, and without the window S2 step 2
  adds.
- **The sort loses to the dates** where two releases link the same
  dependency states and only the consumer's own files differ (0.725
  against 0.846). Those files point the right way wherever one's
  contents (messages, fields, enum values, methods) are contained in the
  other's; the sort misplaces the executable for other reasons. Three
  quarters of those misplacements are within 60 days of the
  executable's date, which is why bounding the displacement (N4) would
  not remove them.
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
  apart, its files, their successive states, and its *lines* of
  development as git branches.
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
  that a file's path is its name) is allowed. Nothing names a vendor, a
  repository or a product.
- **G6. Never worse, per lineage's branch: a test on known corpora, not
  a guarantee.** The settling algorithm will be replaced (S2 step 2).
  On every corpus with a known order (seriate-tuto's, scored as its 0008
  G2b scores order; a downstream's, such as a revision order), per
  lineage's branch, a new default:
  1. never contradicts strict evidence: versions, dominance, containment
     where it is directed, and the dates where the caller declares them
     trusted. Which evidence comes first when two kinds disagree depends
     on what is ordered: for executables, trusted build dates outrank
     dominance, since a consumer may downgrade a dependency, a true
     event, and dominance is wrong on 0.2 to 0.5 % of pairs on
     seriate-tuto's bench; for a source's states, the versions' order
     comes first. Each disagreement is reported: it is either a
     downgrade or a dating error, and the user wants to know of both;
  2. orders at least as many of the related pairs rightly as today's
     sort, on a primary measure fixed before measuring;
  3. where trusted dates agree with the known order everywhere, gives
     the dates' order on every branch. This follows from 1, since
     trusted dates are strict evidence.

  The unit is the lineage's branch, because a branch is what a user reads
  and what a downstream relies on; a history's other lineages are other
  producers. The tolerance (over how many draws, or within how many
  pairs) is fixed in step 2's spec before anything is measured, and the
  results are also reported per release stream where streams are known:
  on seriate-tuto's bench a guarded order of a consumer's own source is
  better than today's sort on the whole (0.883 against 0.835) and worse
  on two streams (0.794 against 0.817, 0.993 against 0.997), so a test
  per stream would fail where the test per branch passes. Rollout: the new algorithm behind a setting until 1 to 3
  hold on both corpora, then the default, today's sort kept behind a
  setting for one release. Byte for byte survives as a test of that
  setting, not of the default.
- **G7. Order by strict evidence, and abstain where it is silent.**
  Versions, dominance and containment are each almost never wrong and
  often silent; the sort's losses are where it answers without evidence.
  Undecided is not parallel:
  - **parallel lines** only where evidence places two snapshots on
    different lines (dominance's chains, an irreducible straddle, a
    revision's ancestry): step 4's question;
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
  repository's): that is one vendor's way of publishing. Protobuf's path
  rule joins what moved; the caller's mapping (G4) joins the rest.
- **N4. Bounded displacement** as a fix for the sort's losses: the
  losses are within the dates' noise (Background). Not refuted; not
  proposed.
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
    its name); **state:** one commit of it; **observed state:** the
    states that agree on the files the executables show, an interval;
  - **line:** a source's line of development (a release branch, `1.7.x`);
  - **manifest:** an executable's pins, and the states they give;
  - **release stream:** one consumer's releases. The tool doesn't know
    streams: a lineage is a producer, and one lineage may hold several
    consumers. Where a step needs streams, its spec says how the caller
    states them;
  - **dominance:** X is dominated by Y when they pin at least one
    distribution in common and, at each, X's version is no newer than
    Y's; strictly, when newer at one;
  - **lineage:** 0499's, unchanged.
- **S2. The steps, in order,** each adding strict evidence (G7):
  1. **Pins in snapshots:** 0494 S1's registrants recorded, and for each
     distribution, the order of its versions (Go: semver, a
     pseudo-version a pre-release carrying its commit time). A known
     case, with its test: a module whose tags were renumbered, a version
     going down while its pseudo-version timestamps go up (S3's
     conflicts show it). Open for that step's spec, a pin with no
     version in the dependencies' sense:
     - the main module's revision, from the bytes: Go since 1.18 records
       `vcs.revision` and `vcs.time` in the build info, the main module
       itself showing as `(devel)`. A revision says by itself whether
       two states are the same; their order needs the commit graph or
       the time;
     - a pin the caller gives where the bytes are silent, as
       `order_hint` is given today: a release's tag, or the version of a
       C++ build's packaging (Bazel paths name a dependency's
       repository, never its version). A downstream that builds
       everything from one repository, one revision per build, has one
       such pin per snapshot: one distribution, dominance the revision
       order.
  2. **A settling algorithm in layers of evidence,** replacing today's
     sort (G6's rollout):
     - layers, each strict and each able to abstain: the versions'
       order and the dominance of pins (this orders manifests, G2), and
       containment of contents where it is directed; and the dates
       where the caller declares them trusted, which for executables
       come before dominance (G6, 1). Each layer can be switched off, so
       that its gain is measured on its own;
     - a fill rule for what the layers leave (G7): the dates, even
       uncertain, then the search, then a stable rule; each placement
       saying which decided it. For a source without dates the fill is
       where the loss is (its open half at 0.77 to 0.80 whatever fills
       it), so the fill is the layer made easiest to replace, and the
       gain there is to come from more evidence, not a better search.

     Dominance assumes that dependencies move together and forward,
     which S3's conflicts check. Measured before its spec, in
     seriate-tuto: dominance with the dates' window, and across
     consumers within one lineage, since in a downstream history one
     lineage commonly holds several consumers; and the guarded orders
     (0008 S11), linear extensions of the strict relation whose free
     choices are made by today's ranks, by the dates, or by fewest
     straddles, which bound what the fill rule can give. Measured so far
     (`analysis/0008/guarded_orders.py`): on executables, the evidence
     filled by the dates orders 0.989, filled by today's ranks 0.986,
     against 0.905 for today's sort alone; on a consumer's own source,
     0.883 guarded against 0.835. The guard is most of the gain; the
     dates fill slightly better than the search where they exist, and
     the search matters where they don't.
  3. **The split by registrant** (0495 N4), a snapshot per pin, scored on
     each source's states.
  4. **A source's lines as branches,** its states ordered by versions
     where the packaging gives them, and by content where it doesn't.
     Content is right where it speaks, and silent on half to two thirds
     of the pairs, so its coverage is reported beside the order. Measured
     in seriate-tuto (0008 S10, stated before computing):
     - a consumer's own source alone, without dates: the strict relation
       of its own files orders 50 % of the pairs of states, at 99.9 %
       precision; settled on those states alone, in their own
       repository, the sort orders them at 0.835, against 0.725 in the
       flat mixture (`analysis/0008/own_states.py`);
     - with the own files as a third kind of evidence, deciding where
       the pins are equal and every directed own file agrees, the pairs
       with equal pins go from 0.846 to 0.900, and all pairs from 0.988
       to 0.989, higher on 20 seeds of 20
       (`analysis/0008/evidence_together.py`).

     Named as part of the step, a late *anti-straddling* stage: evidence
     of adjacency, not of direction; per source; never overriding strict
     evidence, choosing only among the orders it leaves; a straddle it
     cannot remove reported as a candidate branch point. An absence
     between two holders stays unknown, not evidence of adjacency. Its
     premise, on seriate-tuto's bench, in the true order within a line:
     per source, 0.3 % of the (file, line) sequences straddle as the sort
     counts them, 19 % if absence is counted as a content
     (`analysis/0008/straddle_premise.py`); on the store as `extract`
     writes it, sources mixed in one snapshot per executable, each
     snapshot's own files as its lineage's branch renders them, 1.3 %
     and 1.0 % for the two halves of the corpus
     (`analysis/0008/straddle_count.py --branch`). On the downstream's `default`
     lineage, its revisions as the true order: 13 straddled of 17,036
     files, 0.3 % of those at three revisions or more; there, a file's
     absence counted as a content tells nothing, many executables
     sharing one revision.

     The layout is that step's to decide: a ref can't also be a directory of
     refs, so `<history>/<lineage>` can't hold lines beneath it as it
     stands (0499 S2).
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
  - the width of dominance per stream (its fewest chains);
  - the share of executables holding one source at several states.

  The identity of a content is its encoded descriptor, never a rendering
  of it. So files are compared by their encoded bytes, never by the blobs
  in the store: snapshots written by different extractors, or with different
  schemas, render the same bytes differently (an option field by its
  name, or as an unknown field). A lineage's branch is consistent,
  `settle` re-rendering every item with its own kit; `refs/seriate/snapshots/`
  is not.

  seriate-tuto's values and their scripts: `analysis/0008/three_methods.py`
  (per stream), `analysis/0008/two_stage_checks.py` (conflicts),
  `analysis/0008/pin_matrix.py` (one source at several states).
- **S4. What each step's spec shows** before it is implemented: G6's
  three criteria on seriate-tuto's corpus and the downstream's; its gain, measured as
  seriate-tuto 0008 G2b scores order; and the regime card's numbers it
  relies on.

## Alternatives considered

- **Build time as the truth across branches.** Rejected by the purpose:
  a patch on an old line built later is not a later state of anything.
- **One key for a file's identity and for a snapshot's membership.** The
  pin is the right key for membership and the wrong one for identity: a
  file continues under a new module when a repository is repackaged
  (genproto's split in 2023). Two keys, then: the descriptor path for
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

## Test plan

Each step's spec carries its tests. For this one: the regime card's
numbers on seriate-tuto's corpus, reproduced by its scripts (S3).

## Measured outcome

Not applicable: this spec changes no code.
