<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0511 — phase 2 keeps its promise: the revealed snapshots in hint order

Status: implemented
Implemented in: 2026-12-01
App: seriation
Refs: docs/seriation/design.md (phase 2, its five steps; its barriers),
      docs/specs/0451-seriation-the-sort-as-a-library.md (G2, the
        acceptance order, on default settings),
      docs/specs/0510-the-sort-s-phases-by-name-and-a-given-start.md
        (its outcome: the defect found, and left for this spec)

## Background

Phase 2 promises one thing (design.md; `order_hints.rs`, `place`): when
it is done, the snapshots whose hint the sort is shown (the revealed
ones) are in non-decreasing hint order. Its barriers then keep them so
through phases 3 and 4.

It often fails to keep that promise. Over 200 corpora from the test
generator (40 snapshots, 30 revisions, every hint revealed), with the
legacy order and `order_hints` on, phase 2 left hints out of order in
**173**, up to 24 inverted pairs, 1,222 over the 200. From a random
start it failed in 114 of 200, and from the load order in 119. Its only
test of the property used one seed, which happened to pass.

Its barriers make this permanent. The final order had exactly the same
1,222 inverted pairs: phases 3 and 4 may not move a revealed snapshot
past one with another hint, so they can't repair any of it.

The cause, traced on one case (0510's test 8):

    start:   … 7 2 0 1 1 2 5 4 4 …
    packed:  … 0 1 2 2 1 5 4 4 …
    final:   0 1 2 2 1 4 4 5 …

1. **Packing** moves the members of one group to consecutive positions
   around their centroid, one move at a time, and each move shifts the
   snapshots in between. Packing the hint-2 group moved one of its
   members into the hint-1 group, already packed, and split it.
2. **Settling** judges each group by its leftmost member, so it took
   groups 1 and 2 as in order. Settled groups are never moved again, so
   the stray 1 stays after the 2s.

The trace also shows groups placed where the room between their settled
neighbors is smaller than the group (`lo > hi`). They are clamped, and
sometimes end out of order too.

The original implementation in prototools has the same algorithm (its
`sort_snaps/phase2.rs`: packing, leftmost members, the longest
increasing run), and so the same defect. The port reproduced it.

## Goals

- **G1.** After phase 2, the revealed snapshots are in non-decreasing
  hint order, whatever the order it starts from: by construction, with
  no step that breaks it and no step that repairs it.
- **G2.** The algorithm stays the one design.md describes: groups
  packed around their centroids, the longest increasing run of groups
  settled, the others placed between their settled neighbors at the
  position interpolated from the hints. Only how a group is moved
  changes.
- **G3.** On default settings, nothing changes: phase 2 is off, and the
  acceptance corpora (0451 G2) don't run it.

## Non-goals

- **N1.** Changing prototools' own implementation. That is prototools'
  code; a note tells them.
- **N2.** A different placing: the interpolation, the anchors and the
  choice of the settled run are kept as they are.

## Specification

- **S1. A group moves as one block.** Packing (step 2) and placing (step
  4) take the group's members out of the order, then put them back
  together, in their relative order, at one insertion point. Positions
  are counted in the order without them:
  - for packing, the insertion point is the centroid of the members'
    positions, rounded down, less half the group's size, at most the
    number of snapshots left;
  - for placing, the left anchor is the last member of the settled group
    below, the right anchor the first member of the settled group above
    (−1 and the number left when there is none), and the insertion point
    is the interpolated center less half the group's size, kept between
    the two. Since the anchors are in order and the group is out, that
    range is never empty.
- **S2. No block is split.** An insertion point between two snapshots of
  one hint, inside another group's block, moves to that block's nearer
  end, its left end on a tie. Snapshots without a revealed hint are
  never inside a block, so an insertion between them is kept. Within the
  anchors' range, such a block lies entirely between the anchors, so the
  move stays in the range.
- **S3. Why the result is in order.** From packing on, every group is in
  one piece (S2). Its leftmost member then stands for it, so the settled
  groups are in hint order. Each other group is inserted between the
  settled groups around its hint, splitting none, and is settled in
  turn. When all are settled, all are in order.
- **S4. Moves** count the revealed snapshots whose position a step
  changed, at each step that moved them.

## Alternatives considered

- **A fifth step that seals the order** (this spec's first version,
  implemented, tested and replaced): refill the positions the revealed
  snapshots occupy with them sorted by hint. It holds the promise, but
  after the fact. It leaves the faulty steps as they are, makes moves to
  undo some of theirs (6,254 moves on the 200 corpora against 4,707
  here), and swaps a stray snapshot into whatever slot is free, however
  far from where the placing would have put it. It was replaced at the
  user's request for a fix at the source.
- **Judging a group by all its members** at settling, without changing
  how groups move. Packing would still split groups and placing still
  run out of room; that would only see the damage.
- **Sorting all the snapshots by hint, hidden ones included.** That
  would use hints the self-test hides from the sort (0451 S4).

## Test plan

In `seriation/src/tests.rs`:

1. `phase_2_always_sorts_the_revealed`: on 200 generated corpora, from
   the date sort, from the load order, and from a random start with half
   the hints revealed, the revealed snapshots are in non-decreasing hint
   order after phase 2. After the dates, the final order's tau is 0 too:
   the barriers now keep a correct order.
2. `groups_end_whole_and_the_others_keep_their_order`: on 200 corpora
   from random starts, half the hints revealed, each group of one hint
   ends in consecutive positions, and the snapshots without a revealed
   hint keep their starting relative order.
3. 0510's test 8 also asserts that `hints`, listed after a search, leaves
   every hint in order.
4. The existing tests pass, the acceptance corpora's included (G3).

## Measured outcome

- **The defect is gone.** On the same 200 corpora as the Background,
  legacy order and `order_hints` on:

  | | before | blocks (S1, S2) | sealing (replaced) |
  |---|---:|---:|---:|
  | corpora with hints out of order after phase 2 | 173 | 0 | 0 |
  | inverted pairs in the final order, all corpora | 1,222 | 0 | 0 |
  | phase 2's moves, all corpora | 4,966 | 4,707 | 6,254 |

  Moving whole blocks makes fewer moves than the original: no group is
  split and then gathered again.
- **Tests:** the plan's tests pass; the library's 39 tests pass, and the
  acceptance corpora too: phase 2 is off on default settings (G3).
