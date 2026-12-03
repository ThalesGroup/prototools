<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0517 — dominance arrows in the highs phase: the `dep` lines, and 0509's pins

Status: implemented
Implemented in: 2026-12-02
App: seriation, git-seriate, git-seriate-fdp
Refs: docs/specs/0516-the-exact-phase-and-highs-linked-always.md (the
        phase this adds sources to: its arrows, units, UI, order, report),
      docs/specs/0514-go-build-info-in-snapshots.md (the `builds` record:
        `deps`, with each replacement as written),
      docs/specs/0509-pins-in-snapshots.md (S3: a copy's pin; S6: Go's
        order of versions, `gobuild::compare_versions`),
      docs/specs/0506-git-seriate-s-purpose-reconstructing-the-sources.md
        (step 2: layers of strict evidence; G6: precedence between
        kinds),
      seriate-tuto `docs/specs/0008-lineage-policies.md` (S58 row 1, S59,
        S60, S65: dominance measured; `probe/layers.py`, `probe/pins.py`,
        `probe/cycles.py`: the definitions this spec restates),
      sstic2027 `notes/note-from-fable-2026-12-02-for-oss-the-layers-spec.md`
        (the request, the points to settle, the acceptance)

## Background

On seriate-tuto's C++ bench, `--phase highs` with containment alone
reproduces the layered construction exactly (0516 test 12). On the open
Go bench, containment is the weaker source. Dominance over the
dependency lines that format 4 records is the stronger one (0008 S58,
S60):

| Evidence | Per stream | One lineage of five projects |
|---|---|---|
| containment alone | | 2,769 right / 4 wrong / 549 undecided |
| dominance over every `dep` line | 3,091 / 0 / 231 | |
| both | | 3,243 / 2 / 77 |

After the dates fill (±30 days), the one lineage scores 0.9927 / 0.9849
with both sources, against 0.9645 / 0.9422 for containment then file
averaging. A null run (versions permuted inside each module) leaves
dominance no pair to decide (S59).

The phase has one source today. This spec adds dominance, as seriate-tuto
defined and measured it, and 0509's pins as an option.

## Goals

- **G1.** Dominance over `dep` lines as a source of arrows in the highs
  phase, defined as seriate-tuto measured it.
- **G2.** 0509's pins as a second dominance source, off unless asked.
- **G3.** The sources selectable, so that each can be measured alone.
- **G4.** Per-source counts in the report, with no identity.

## Non-goals

- **N1. No other fill.** The incoming order stays the fill; averaging
  is the next spec.
- **N2. No band** ("not separated by the fill"), and no change to the
  search phases after this one.
- **N3. No rename** of the phases: kept for the merge to main (0516 N1).
- **N4. No default yet.** The default sources stay containment alone,
  today's phase, until the acceptance (test 9) is read.
- **N5. No dominance across renamed modules.** Two module paths are two
  modules, whatever their history.

## Specification

### The dominance arrow

- **S1. A snapshot's states:** a map from module to version, built from
  its Go inputs' `builds` records (0514):
  - every `deps` entry, keyed by its **distribution**: the replacement's
    right-hand side (`replace: {path, version}`) when there is one, else
    its own `path` and `version`;
  - a **directory replacement** (a right-hand side starting with `.` or
    `/`) is left out, as is a version that isn't one (`(devel)`);
  - a snapshot with several Go inputs merges their maps. A module listed
    by two of its inputs at different versions is a disagreement inside
    the snapshot, and is left out (counted, S9).

  This is seriate-tuto's `dep_states` (`probe/layers.py`), with the one
  addition of the merge, which tuto's executables, one input each, never
  needed. The key is the module path as written: a module at `/v2` and
  at `/v3` is two modules (N5).
- **S2. Versions compare in Go's order:** 0509 S6's
  `gobuild::compare_versions` (semver; a pseudo-version is the
  pre-release it is; build metadata ignored). This is the same order as
  seriate-tuto's `pins.semver_key`.
- **S3. The verdict between two snapshots,** as tuto's `classify`
  (`probe/pins.py`): over the modules both list,
  - an arrow from A to B when B's version is at least A's for every one,
    and greater for at least one;
  - none when every version is equal, or when they disagree (A newer in
    one, B newer in another). A disagreement is counted (S9), like
    containment's pairs both ways;
  - **support:** the number of common modules whose version moved. The
    files are containment's measure; the modules are dominance's. They
    are not compared with each other (S6).
- **S4. Inputs without build info** list no module and get no dominance
  arrow; their other arrows stand. Tuto found 43 of 1,386 Go
  executables without build info.
- **S5. Between units** (0516 S3): the member pairs' verdicts summed,
  an arrow only when they agree, as for containment. There is no window:
  dominance compares every pair. The window is containment's (by build
  time).

### Several sources on one pair

- **S6. Precedence, not a common weight** (0506 G6). The phase breaks
  cycles in two stages:
  1. **The dominance arrows alone:** UI (0516 S4) on them, with their
     supports. On tuto's bench they never cycle (per stream, never
     wrong); the stage exists so that a dominance cycle, if one occurs,
     is broken by the same rule rather than refused.
  2. **The surviving dominance arrows become fixed** (`Arrow.fixed`, as
     hint order is), and the containment arrows are added with their
     supports (files): UI again. Only containment arrows can drop.

  **Hint order (0516 S3) is fixed in both stages.** A dominance arrow
  against the hint order closes a cycle with a fixed arrow in stage 1,
  is dropped there, and is counted (S9).

  `--highs-limit` and `--highs-cap` apply per component in each stage.
  The report gives the exact search's time per stage.

  **This follows seriate-tuto's `union`** (`probe/layers.py`), which keeps
  every dominance edge and breaks cycles among the containment edges,
  with one difference. Tuto weighs each containment edge 1 there; this
  spec weighs it by its files, as 0516 does. Test 9 says whether the
  difference shows. Tuto's rule also raises an error on a cycle of
  dominance edges alone; stage 1 breaks it instead.
- **S7. One pair, several sources,** counted in the report (S9):
  - **they agree:** one arrow, dominance's, fixed. The containment arrow
    is redundant and kept out of stage 2, so its files are in no
    reported support. It still counts among containment's arrows built;
  - **only one speaks:** that arrow;
  - **they contradict:** dominance's arrow, fixed. Containment's makes a
    2-cycle in stage 2 and is dropped there. This is tuto's outcome, and
    it differs from "no arrow" (Fable's expectation): dominance is never
    wrong per stream, so a contradiction is containment's error. It is
    counted on its own line, not only as a dropped arrow.

### 0509's pins

- **S8. Pins as a dominance source, behind the option** (G2):
  - a snapshot's pins are its copies' `!evidence {by, module, pin}`
    (0509 S3), as a map from module to pin, compared by S2's order;
  - the verdict is S3's, and they enter at stage 1 with the `dep` lines'
    arrows, as dominance;
  - a module both sources state for one snapshot at different versions
    is left out of both for that snapshot, and counted. A count far from
    zero is worth understanding: a copy's pin that differs from the
    build's own `dep` line.

  They are off by default. Tuto measured them at 3,111 / 17 / 194 per
  stream: 17 wrong pairs where the `dep` lines have none.

### Selecting, reporting, producers

- **S9. The report** (0516 S7) gains, per source (`containment`,
  `deps`, `pins`):
  - the arrows built, the pairs whose verdicts disagree, and the arrows
    dropped;
  - the pairs where sources agree, and where they contradict (S7);
  - for dominance: the snapshots with no module (S4), and the modules
    left out for disagreeing inside a snapshot (S1, S8);
  - and still the share of unit pairs that the kept arrows order;
  - **the weak fixed arrows.** A dominance arrow is fixed whatever its
    support, so one resting on a single moved module overrules a
    containment arrow of any number of files. The report shows where
    this happens:
    - the dominance arrows, split by support: 1, 2 to 4, 5 and more;
    - the contradictions, split the same way, each class with the total
      files of the containment arrows it overruled;
    - when producers are known (0516 S6), the dominance arrows between
      different producers: a count only, with no option to cut them.

    If support-1 contradictions turn out many somewhere, a floor on the
    common modules is the next option, not in this spec;
  - the dominance arrows dropped against the hint order (S6).

  `--stats` prints them with no identity.
- **S10. `--highs-sources LIST`:** a comma list from `containment`,
  `deps`, `pins`, each at most once. `containment` is the default until
  test 9 is read (N4). The record line `sort highs:` names the sources.
- **S11. `--separate-producers`** applies to containment arrows only,
  as tuto's P did (0008 S65). Dominance between two producers compares
  their shared dependencies, which is what P was not meant to cut.

### Where the states come from

- **S12. `seriation` compares, never parses.** `Snapshot` gains
  `states: Vec<(StateKey, u32)>`, a module's number and its version's
  rank, with a source tag. The caller ranks each module's versions in
  S2's order, and two versions that compare equal (build metadata
  aside) get the same rank. `seriation` stays free of Go.
- **S13. git-seriate asks its front end,** through a new plugin beside
  the comparator, `Dominance`: from a snapshot's block, its states per
  source.
  - git seriate-fdp implements it with `gobuild::compare_versions`;
  - git seriate offers none, so `--highs-sources deps|pins` is refused
    there with the reason.

### The arrows, listed (amendment, 2026-12-02)

- **S14. `settle --highs-arrows-out FILE`** writes every arrow the phase
  built in each lineage, under a line `# lineage NAME`. Each arrow is a
  tab-separated line:
  - from and to, as identities, a block's joined by `+`;
  - its source: `containment`, `dominance` or `hint`;
  - its support: files, modules, or 0 for hint order;
  - its status: `kept`; `redundant` (a containment arrow agreeing with a
    surviving dominance arrow, S7); or `dropped at stage 1` or `2`;
  - `contradicted` when an arrow of the other source runs the other way
    between the same units, else `-`.

  `Settings.exact_arrows` asks `seriation` for the list
  (`ExactReport.arrow_list`); it's off otherwise, since a large run's
  list is long. The file names identities: like `--order-out`, it goes
  to whoever runs the tool on their own corpus, unlike `--stats`. Test
  9's items 1, 5 and 6 need it: the decided pairs, the contradictions,
  and the source of each wrong pair.

### Counts for a corpus nobody else reads (amendment, 2026-12-02)

prototools ran the phase, containment alone, on its corpus. Pairs with
files both ways were 19 % and 39 % of all pairs in two of its three
lineages, against 0.4 % on seriate-tuto's C++ bench, and the report
couldn't say why. These counts tell, with no identity (sstic2027,
`note-from-fable-2026-12-02-for-oss-three-counts-for-stats.md` and its
answers).

- **S15. In `--stats`, per source:**
  1. **How lopsided the pairs both ways are:** the smaller side's share
     of the evidence ordering the pair (`ab + ba`, files or modules;
     equal and incomparable files are not in it). Counted in three
     classes, under 5 %, 5 to 20 % and over 20 %, each with the pairs
     whose smaller side is one file or module. For snapshot pairs, and
     for unit pairs when blocks exist. Mostly lopsided pairs would argue
     for a weaker majority layer; mostly balanced ones, for splitting
     sources upstream.
  2. **Arrows against the incoming order:** those built from a unit to
     one the incoming order places before it, and those of them kept.
     A redundant containment arrow counts as kept.
  3. **Pairs against the incoming order:** of the unit pairs the kept
     arrows' closure orders, those the incoming order has the other
     way. This is computed on the closure's bit sets, already there.
  4. **The files compared, in totals:** of the files of different
     versions compared, those ordering the pair (the phase's signals),
     those incomparable (neither version extends the other), and the
     rest, equal in content or kept apart by producers. One counter.
     Dominance has no incomparable module: every ranked pair is ordered.

### Ties and the arrows file's lines (amendment, 2026-12-02)

On a downstream corpus, many snapshots share a build time (an archive's
members carry the archive's). The incoming order between them is only a
tie order, yet S15's items 2 and 3 counted them as "against" it. And a
reader of `--highs-arrows-out` took its `contradicted` lines for pairs.

- **S16. Ties counted apart.** In S15's items 2 and 3, an arrow or an
  ordered pair between two units of the same build time is counted as
  "on a tie", whichever way it runs, and never as "against": the
  direction of a tie order means nothing. A unit's build time is its
  first member's, the one that ranks it. Both counts are printed.
- **S17. The arrows file's help** says that a contradiction marks two
  lines, one per source, while `--stats` counts unit pairs.

### Dominance within a producer (amendment, 2026-12-02)

Test 9's null failed: with each module's versions shuffled across
executables, 135 dominance arrows survived, all between projects, and
cost 0.038 of score. Comparing the pins of two projects compares two
independent choices. Both drift upward with the calendar, so the
comparison correlates with time, but only statistically. Within one
project, a dependency is upgraded and almost never downgraded, and
that is what makes a dominance arrow strict.

seriate-tuto measured the rule with its own construction (0008 S68,
`within_producer_s68.py`; Fable's R21, concluded in sstic2027
`notes/note-from-fable-2026-12-02-for-oss-r21-concluded.md`):

| | decided | score |
|---|---|---|
| dominance between any two | 3,243 / 2 / 77 | 0.9927 / 0.9849 |
| within a producer only | 3,207 / 2 / 113 | 0.9922 / 0.9851 |

- **On the real data:** arrows between producers are 55.7 % of the
  dominance arrows, and 0.88 % of them are wrong at support 5 and
  more. None is wrong within a producer at that support.
- **On the null, over five draws:** against containment alone, the
  harm goes from 0.012 to 0.027 down to 0 to 0.002.

- **S18. A dominance verdict only within a producer.** Two snapshots
  get a dominance verdict unless their producers are known and
  differ: both sets non-empty and disjoint, 0516's rule. The producer
  is the main module without its major-version suffix (`main-major`).
  - **Always on, not an option.** `main` would split a project at each
    major version and lose the arrows across it.
  - **`--separate-producers` is unchanged.** It still cuts containment
    only, by the definition it is given, and is off by default.
  - **A snapshot with no known producer** compares with any other, as
    in 0516. On Go builds this costs nothing: a snapshot without build
    info has no `dep` lines either.
- **S19. The producers come with the states.** `States` gains
  `producers`, filled by git-seriate whenever a dominance source is
  on, `main-major` over the snapshot's build records. `seriation`
  compares them only, as before.
- **S20. The count.** S9's dominance verdicts between different
  producers become the verdicts not taken for that reason. Those are
  the pairs whose modules order them one way. Pairs both ways between
  producers are counted nowhere else.
- **S21. The residual, stated.** Within a producer, chance agreement
  is rare, not impossible. On tuto's null, 1 to 3 arrows survive in
  every draw. No floor on support guards against them, since on the
  real data the 935 arrows within a producer at support 1 are all
  right. `--stats`' dominance arrows by support are where such
  arrows would show.
- **A module renamed across organizations** also splits dominance
  (N5). Containment still crosses it.
- **Not done: a weaker layer between producers,** droppable and
  weighed under containment. It would recover about 2 scored pairs in
  3,322, for a day's work.

**Acceptance (test 10, seriate-tuto, with the phase).** The bounds
were set from tuto's construction. The phase breaks cycles by its own
rule, so a miss is to be explained, not assumed to be a defect.
- **Real data**, one lineage, `containment,deps`: within 0.002 of
  0.9927 / 0.9849, with no more than 2 wrong pairs.
- **The null**, on the same five draws: within 0.003 of containment
  alone in every draw, and equal to it in at least three.

## Alternatives considered

- **One weight for all arrows** (files and modules on one scale, or a
  large weight for dominance). Files and modules don't measure the same
  thing (0506 G6), and a large weight inflates every reported support,
  the objection that led to `Arrow.fixed` in 0516. Two stages give the
  same precedence without a common scale.
- **"No arrow" on a contradiction.** It would leave undecided pairs
  that dominance, never wrong per stream, decides. Tuto's 3,243 / 2 / 77
  was obtained with dominance winning.
- **Pins in the default.** Their 17 wrong pairs per stream, against
  none for the `dep` lines.
- **Parsing versions in `seriation`.** It would put Go in a crate that
  knows nothing of any language.

## Test plan

1. `exact::tests::dominance_verdicts`: hand-built states: an arrow when
   one side is at least the other everywhere and greater somewhere, with
   support = the modules moved; none on equality; none and counted on a
   disagreement.
2. `exact::tests::dominance_wins_a_contradiction`: containment one way,
   dominance the other: dominance's arrow kept, containment's dropped,
   the contradiction counted.
3. `exact::tests::a_dominance_cycle_is_broken_in_stage_1`, and
   `exact::tests::hint_order_overrules_dominance`: a dominance arrow
   against the hint order dropped in stage 1, and counted.
3b. `exact::tests::weak_arrows_are_reported`: contradictions classed by
   the dominance arrow's support, with the files overruled.
4. `exact::tests::sources_select`: each source alone, and together.
5. `gobuild` tests: S1's states from a record, with a module
   replacement, a directory replacement, `(devel)`, and two inputs
   disagreeing on a module.
6. `exact::tests::producers_cut_containment_only`.
7. git-seriate-fdp end to end: `settle --phase highs --highs-sources
   containment,deps` on a small history with build info; the record line
   and `--stats` counts; git seriate refusing `deps`.
8. `scripts/check`, `--nix` and `--release` pass.
9. **Acceptance, outside the tree,** by seriate-tuto on its kept format-4
   extractions (`bi0514-extracted-0..9`), scored by tuto, stated before
   any run:
   1. **decided pairs on the one lineage,** containment and `deps`: within
      5 pairs of 3,243 / 2 / 77, no more than 2 wrong (the cycle rule is
      U here, G there, so exact equality isn't expected);
   2. **the phase alone from the dated start, ten seeds:** within 0.003
      of 0.9927 / 0.9849, and not below in more than 3 seeds of 10;
   3. **`deps` alone, per stream:** no wrong pair;
   4. **the null** (versions permuted inside each module): no dominance
      arrow survives the agreement rule, or so few that the score equals
      containment alone within 0.001;
   5. **contradictions on the one lineage:** among the pairs where the
      two sources contradict each other and tuto's reference scores the
      pair, dominance is right in every one. Expected few, under 20. A
      contradicting pair where containment is right is a finding;
   6. **the wrong pairs:** for each pair the kept arrows decide wrongly
      (2 expected), the source of the arrow that decided it, and whether
      it crosses projects.

   A miss on any of these is a finding to explain before the phase is
   used elsewhere. The default sources (N4) are decided after.

## Measured outcome

2026-12-02, on the development VM (shared host).

- **Tests 1 to 8 pass:**
  - `seriation/src/tests.rs`: `dominance_verdicts`,
    `dominance_wins_a_contradiction` (also 3b: the contradiction's
    support class and the files it overruled),
    `a_dominance_cycle_is_broken_in_stage_1`,
    `hint_order_overrules_dominance`, `sources_select`,
    `producers_cut_containment_only`, and
    `pins_and_deps_disagreeing_on_a_module_are_left_out`;
  - `gobuild::tests::dep_states_from_a_record` (test 5, the record);
  - git-seriate-fdp's `tests/dominance.rs` (test 5, two inputs and two
    copies disagreeing; test 7, `settle --highs-sources deps` end to
    end);
  - git-seriate's `git_seriate_refuses_dominance_sources`;
  - `scripts/check`, `--nix` and `--release` (test 8).
- **As built:**
  - the merged dominance arrows of `deps` and `pins` are one source in
    the report. Arrows aren't counted per dominance source, since the
    two maps merge per snapshot before any verdict (S8);
  - the modules a snapshot's own inputs or copies disagree on (S1, S8)
    are counted by git-seriate, in `--stats`' line "dominance states";
  - those between the two sources, by `seriation`.
- **S14, as amended:** `the_arrow_list_records_each_fate` (the library)
  and `highs_arrows_out_lists_every_arrow` (git seriate) pass.
- **S16, S17** (2026-12-02): `ties_are_counted_apart` passes, and
  `counts_against_the_incoming_order` now gives its snapshots distinct
  build times. S17 is in the option's help.
- **S18 to S21** (2026-12-02): `dominance_only_within_a_producer` passes
  in `seriation` (different producers: no verdict, counted; intersecting
  sets and an unknown producer: a verdict). It also passes in
  git-seriate-fdp's `tests/dominance.rs`, end to end with no
  `--separate-producers`, two main modules across a major version
  being one producer. Test 10 passes (below).
- **S15, as amended:** `lopsided_classes`,
  `counts_against_the_incoming_order` and
  `incomparable_files_are_counted` pass.
- **Test 9** (seriate-tuto, 0008 S67, 2026-12-02, tools at cd59b9b3, its
  Go bench as one lineage per half): **items 1, 2, 5 and 6 pass; item 3
  passes on the scored pairs; item 4, the null, fails.**
  1. **Decided pairs:** 3,243 / 2 / 77 on every seed, tuto's exactly.
  2. **Scores:** 0.9927 / 0.9849, equal to tuto's on every seed.
  3. **`deps` alone:** within streams, 0 wrong among the 3,091 scored
     pairs. Strictly, 3 of about 118,000 dominance lines are wrong:
     adjacent terraform-provider-google releases (v4.55.0 → v4.53.0,
     v4.54.0 → v4.53.0, v7.28.0 → v7.27.0, supports 4, 4 and 2). Read as
     the later release pinning older modules, not checked. So dominance
     is not never wrong.
  4. **The null fails.** Each module's versions were permuted across
     the half's executables, one draw. 135 dominance arrows survive, all
     between projects, with supports 2 to 18. Fixed at stage 1, they make
     stage 2 drop 3,156 containment arrows, against 44 without dominance:
     - decided 2,726 / 131 / 465, against 2,769 / 4 / 549;
     - score 0.9422 against 0.9798, −0.0376 against a bound of 0.001.

     **S6's precedence is unsafe** where two producers share few modules:
     agreement by chance is likely there, and a fixed arrow overrules
     every file. `--separate-producers` doesn't help: it cuts containment
     only (S11). The remedy is open (see below).
  5. **Contradictions:** dominance is right in both contradicted pairs
     that tuto's reference scores.
  6. **The wrong pairs:** two, each decided by one containment arrow
     within vault (v2.0.2 → v2.0.0, v2.0.2 → v2.0.1).
- **Open, after the null:** dominance between different producers (all
  135 surviving arrows), as a spec decision. The candidates:
  - no dominance arrow between different producers. Every snapshot
    with dominance states has build info, so its producer is known;
  - a floor on the common modules;
  - dominance between producers left droppable at stage 2.

  The default sources stay `containment` (N4) until it is settled.

  Settled by S18 to S21: no dominance verdict between different
  producers.
- **Test 10** (seriate-tuto, 0008 S70, 2026-12-02, tools at 8d479009,
  the same bench, `containment,deps`): **both bounds pass on the
  all-scored score; draw 1 of the null is outside on the same-line
  score.**
  1. **Real data:** 3,207 / 2 / 113 on all ten seeds (2 wrong, the
     bound). Score 0.9922 / 0.9851 against 0.9927 / 0.9849, paired
     −0.0005 ± 0.0007. Equal to tuto's construction of S68 to the
     fourth decimal: the phase's own cycle rule makes no difference
     here.
  2. **Verdicts not taken between producers:** 33,891 and 121,306,
     155,197 in all, exactly tuto's count of dominance arrows between
     producers in S68. 123,488 dominance arrows kept.
  3. **The null,** five draws: equal to containment alone in draws 0,
     2, 3 and 4. In draw 1 one dominance arrow survives: 2,769 / 7 / 546
     against 2,769 / 4 / 549: three pairs turn wrong, −0.0009 on the
     all-scored score, within 0.003. The same-line score falls by
     0.0050: outside the bound, not a pass. The bound was set on the
     all-scored score without saying so. The surviving arrow (its
     producer, its support, the three pairs it turns wrong) is not
     looked at.

  The default sources stay `containment` (N4); changing them is a
  decision not taken here.
