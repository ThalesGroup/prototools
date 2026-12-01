// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Phase 2: the snapshots with an order hint placed in hint order
//! (design.md).

use std::collections::BTreeMap;

use crate::state::SortState;

/// Place the revealed snapshots in non-decreasing hint order (design.md,
/// spec 0511). Returns the number of moves: the revealed snapshots whose
/// position changed, counted at each step that moved them.
///
/// Every group of one hint is moved as one block, and a block is never
/// inserted inside another group's: so once packed, a group stays in one
/// piece, its leftmost member stands for it when the groups are settled,
/// and a group placed between its settled neighbors always has room. The
/// result is in hint order by construction.
pub(crate) fn place(state: &mut SortState) -> usize {
    let n = state.n();
    let mut groups: BTreeMap<u64, Vec<u32>> = BTreeMap::new();
    for pos in 0..n {
        let sid = state.sid_at[pos];
        if let Some(hint) = state.snaps[sid as usize].hint {
            groups.entry(hint).or_default().push(sid);
        }
    }
    if groups.is_empty() {
        return 0;
    }
    let mut moves = 0;

    // Pack each group of two or more around its centroid, rounded down.
    for sids in groups.values() {
        if sids.len() < 2 {
            continue;
        }
        let len = sids.len();
        let sum: usize = sids
            .iter()
            .map(|&s| state.pos_of[s as usize] as usize)
            .sum();
        let centroid = sum / len;
        let at = centroid.saturating_sub((len - 1) / 2).min(n - len);
        moves += insert_block(state, sids, |_, _| at);
    }

    // Every group is in one piece now: in the groups' order, the longest
    // non-decreasing run of their hints is settled.
    let mut seq: Vec<(u32, u64)> = groups
        .iter()
        .map(|(&hint, sids)| (leftmost(state, sids), hint))
        .collect();
    seq.sort_by_key(|&(leftmost, _)| leftmost);
    let hints: Vec<u64> = seq.iter().map(|&(_, h)| h).collect();
    let mut settled: Vec<u64> = longest_nondecreasing(&hints)
        .into_iter()
        .map(|i| hints[i])
        .collect();

    // The others, in hint order, each between its nearest settled neighbors,
    // at the position interpolated from the hints.
    let others: Vec<u64> = groups
        .keys()
        .copied()
        .filter(|h| settled.binary_search(h).is_err())
        .collect();
    for hint in others {
        let below = settled.iter().rev().find(|&&h| h < hint).copied();
        let above = settled.iter().find(|&&h| h > hint).copied();
        let sids = &groups[&hint];
        let len = sids.len() as i64;
        moves += insert_block(state, sids, |rest, state| {
            // In `rest`, the order without the group: the last member of the
            // settled group below, and the first of the one above.
            let index = |h: u64, last: bool| {
                let mut at = rest
                    .iter()
                    .enumerate()
                    .filter(|&(_, &s)| state.snaps[s as usize].hint == Some(h))
                    .map(|(i, _)| i as i64);
                if last {
                    at.next_back().unwrap()
                } else {
                    at.next().unwrap()
                }
            };
            let left = below.map_or(-1, |h| index(h, true));
            let right = above.map_or(rest.len() as i64, |h| index(h, false));
            let center = match (below, above) {
                // No settled group above: right after the one below.
                (_, None) => left + 1,
                (None, Some(r)) => (right as f64 * hint as f64 / r as f64).round() as i64,
                (Some(l), Some(r)) => {
                    let fraction = (hint - l) as f64 / (r - l) as f64;
                    (left as f64 + (right - left) as f64 * fraction).round() as i64
                }
            };
            // Between the two, which always leaves room: the group is out.
            (center - (len - 1) / 2).clamp(left + 1, right) as usize
        });
        let at = settled.partition_point(|&h| h < hint);
        settled.insert(at, hint);
    }
    moves
}

/// The position of the first of `sids` in the current order.
fn leftmost(state: &SortState, sids: &[u32]) -> u32 {
    sids.iter()
        .map(|&s| state.pos_of[s as usize])
        .min()
        .unwrap()
}

/// Take `sids` out of the order and put them back as one block, in their
/// current relative order, at the index `at` chooses in the order without
/// them (`rest`). An index inside another group's block, between two
/// snapshots of one hint, moves to that block's nearer end (its left end on
/// a tie), so that no block is split. Returns how many of `sids` moved.
fn insert_block(
    state: &mut SortState,
    sids: &[u32],
    at: impl FnOnce(&[u32], &SortState) -> usize,
) -> usize {
    let mut members = sids.to_vec();
    members.sort_by_key(|&s| state.pos_of[s as usize]);
    let rest: Vec<u32> = state
        .sid_at
        .iter()
        .copied()
        .filter(|s| !members.contains(s))
        .collect();
    let hint = |i: usize| state.snaps[rest[i] as usize].hint;
    let mut at = at(&rest, state).min(rest.len());
    let inside =
        |i: usize| i > 0 && i < rest.len() && hint(i - 1).is_some() && hint(i - 1) == hint(i);
    if inside(at) {
        let (mut lo, mut hi) = (at, at);
        while inside(lo) {
            lo -= 1;
        }
        while inside(hi) {
            hi += 1;
        }
        at = if at - lo <= hi - at { lo } else { hi };
    }
    let before: Vec<u32> = members.iter().map(|&s| state.pos_of[s as usize]).collect();
    let mut order = rest[..at].to_vec();
    order.extend_from_slice(&members);
    order.extend_from_slice(&rest[at..]);
    state.adopt_order(&order);
    members
        .iter()
        .zip(before)
        .filter(|&(&s, was)| state.pos_of[s as usize] != was)
        .count()
}

/// The indices of a longest non-decreasing subsequence of `seq`.
fn longest_nondecreasing(seq: &[u64]) -> Vec<usize> {
    if seq.is_empty() {
        return Vec::new();
    }
    let mut tails: Vec<u64> = Vec::new();
    let mut tail_idx: Vec<usize> = Vec::new();
    let mut predecessor: Vec<Option<usize>> = vec![None; seq.len()];
    for (i, &v) in seq.iter().enumerate() {
        let p = tails.partition_point(|&t| t <= v);
        if p == tails.len() {
            tails.push(v);
            tail_idx.push(i);
        } else {
            tails[p] = v;
            tail_idx[p] = i;
        }
        predecessor[i] = p.checked_sub(1).map(|q| tail_idx[q]);
    }
    let mut result = Vec::with_capacity(tails.len());
    let mut cur = tail_idx.last().copied();
    while let Some(i) = cur {
        result.push(i);
        cur = predecessor[i];
    }
    result.reverse();
    result
}

#[cfg(test)]
mod tests {
    use super::longest_nondecreasing;

    #[test]
    fn longest_nondecreasing_keeps_ties() {
        assert_eq!(longest_nondecreasing(&[]), Vec::<usize>::new());
        assert_eq!(longest_nondecreasing(&[3, 1, 2, 2, 5, 4]), vec![1, 2, 3, 5]);
        assert_eq!(longest_nondecreasing(&[5, 4, 3]).len(), 1);
    }
}
