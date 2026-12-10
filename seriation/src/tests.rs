// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Tests of the sort as a whole, and of each score's incremental operations
//! against a full computation (spec 0451, test plan).

use std::collections::HashMap;

use crate::greedy::Search;
use crate::interleaving::Untangle;
use crate::state::{EdgeSearch, SortState};
use crate::*;

/// SplitMix64, for deterministic test data.
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Contents from a map, `(file, version) -> text`.
struct Texts(HashMap<(FileId, VersionId), Vec<u8>>);

impl Contents for Texts {
    fn fetch(&mut self, file: FileId, version: VersionId) -> Result<Vec<u8>, BoxError> {
        Ok(self.0[&(file, version)].clone())
    }
}

/// A history of `files` files over `revisions` revisions, each file growing
/// by a line now and then, and `n` snapshots of it, each holding a random
/// subset of the files at a random revision. Version `r` of a file is its
/// text at revision `r`, deduplicated: the version is the revision at which
/// the file last changed.
fn history(seed: u64, n: usize, files: u32, revisions: u64) -> (Vec<Snapshot>, Texts) {
    let mut rng = Rng(seed);
    // last_change[f][r]: the revision of file f's text at revision r.
    let mut texts = HashMap::new();
    let mut last_change = vec![vec![0u64; revisions as usize]; files as usize];
    for f in 0..files {
        let mut text = String::new();
        let mut changed = 0;
        for r in 0..revisions {
            if r == 0 || rng.below(3) == 0 {
                text.push_str(&format!("line {r} of file {f}\n"));
                changed = r;
                texts.insert((f, r as u32), text.clone().into_bytes());
            }
            last_change[f as usize][r as usize] = changed;
        }
    }
    let snapshots = (0..n)
        .map(|i| {
            let r = rng.below(revisions);
            let items = (0..files)
                .filter(|_| rng.below(4) != 0)
                .map(|f| (f, last_change[f as usize][r as usize] as u32))
                .collect();
            Snapshot {
                identity: format!("snap-{i:03}"),
                // A day per revision, give or take two.
                build_time: (r as i64 + rng.below(5) as i64 - 2) * 86_400,
                order_hint: Some(r),
                items,
                producers: Vec::new(),
                states: Default::default(),
            }
        })
        .collect();
    (snapshots, Texts(texts))
}

fn loaded(snapshots: &[Snapshot], texts: &mut Texts) -> SortState {
    let mut state = SortState::load(snapshots, 100).unwrap();
    state.sort_by_build_time();
    state
        .build_edges(
            texts,
            &LinesChars,
            std::time::Duration::from_secs(30 * 86_400),
        )
        .unwrap();
    state
}

/// Random moves, each probed then made: the probe's delta equals the
/// change of the full score, and `begin` then `end` leave the state as it
/// was.
fn check_incremental(s: &mut dyn Search, rng: &mut Rng) {
    let n = s.n() as u64;
    for _ in 0..200 {
        let from = rng.below(n) as u32;
        let to = rng.below(n) as u32;
        if from == to {
            continue;
        }
        let (before, rank) = (s.score(), s.rank());
        s.begin(from, rank[from as usize]);
        let delta = s.probe(from, to);
        s.end(from);
        assert_eq!(s.score(), before, "begin then end changed the score");
        assert_eq!(s.rank(), rank, "begin then end changed the ranks");
        s.commit(from, to);
        assert_eq!(s.score(), before + delta, "move {from} -> {to}");
    }
}

#[test]
fn the_edge_score_probe_matches_a_full_computation() {
    let (snapshots, mut texts) = history(1, 40, 6, 30);
    let mut state = loaded(&snapshots, &mut texts);
    check_incremental(&mut EdgeSearch::new(&mut state), &mut Rng(2));
}

#[test]
fn the_interleaving_probe_matches_a_full_computation() {
    let (snapshots, mut texts) = history(3, 40, 6, 30);
    let state = loaded(&snapshots, &mut texts);
    check_incremental(&mut Untangle::new(&state), &mut Rng(4));
}

#[test]
fn the_edge_ranks_count_each_edge_at_both_ends() {
    let (snapshots, mut texts) = history(5, 20, 4, 15);
    let mut state = loaded(&snapshots, &mut texts);
    let edges = state.edge_count();
    let search = EdgeSearch::new(&mut state);
    // Every edge adds +1 at each end if it disagrees, −1 if it agrees.
    let disagreeing = -search.score();
    let agreeing = edges as i64 - disagreeing;
    let ranks: i64 = search.rank().iter().sum();
    assert_eq!(ranks, 2 * (disagreeing - agreeing));
    assert!(edges > 0);
}

#[test]
fn a_growing_history_comes_back_in_order() {
    let (snapshots, mut texts) = history(6, 60, 8, 40);
    let sorted = sort(&snapshots, &mut texts, &LinesChars, &Settings::default()).unwrap();
    let after_build_time = sorted.phases[1].tau;
    let last = sorted.phases.last().unwrap();
    assert!(last.tau >= after_build_time, "{:?}", sorted.phases);
    assert!(last.tau > after_build_time, "the content should help");
    assert!(sorted.phases[3].comparisons > 0);
}

#[test]
fn shuffling_the_input_changes_nothing() {
    let (snapshots, mut texts) = history(8, 50, 6, 30);
    let settings = Settings::default();
    let sorted = sort(&snapshots, &mut texts, &LinesChars, &settings).unwrap();
    let identities = |s: &[Snapshot], order: &[usize]| -> Vec<String> {
        order.iter().map(|&i| s[i].identity.clone()).collect()
    };
    let mut shuffled = snapshots.clone();
    let mut rng = Rng(9);
    for i in (1..shuffled.len()).rev() {
        shuffled.swap(i, rng.below(i as u64 + 1) as usize);
    }
    let again = sort(&shuffled, &mut texts, &LinesChars, &settings).unwrap();
    assert_eq!(
        identities(&snapshots, &sorted.order),
        identities(&shuffled, &again.order)
    );
    // The same reports, a move's snapshots named by identity: their
    // indices are into the input, which the shuffle changes.
    type Named = Vec<(PhaseReport, Vec<[Option<String>; 3]>)>;
    let named = |s: &[Snapshot], phases: &[PhaseReport]| -> Named {
        let id = |i: Option<usize>| i.map(|i| s[i].identity.clone());
        phases
            .iter()
            .map(|p| {
                let ids = p
                    .moved
                    .iter()
                    .map(|m| [id(Some(m.snapshot)), id(m.after), id(m.before)])
                    .collect();
                let mut p = p.clone();
                for m in &mut p.moved {
                    (m.snapshot, m.after, m.before) = (0, None, None);
                }
                (p, ids)
            })
            .collect()
    };
    assert_eq!(
        named(&snapshots, &sorted.phases),
        named(&shuffled, &again.phases)
    );
}

#[test]
fn order_hints_put_the_hinted_snapshots_in_hint_order() {
    let (mut snapshots, mut texts) = history(10, 40, 6, 30);
    // Build times that say nothing.
    for s in &mut snapshots {
        s.build_time = 0;
    }
    let settings = Settings {
        order_hints: true,
        ..Settings::default()
    };
    let sorted = sort(&snapshots, &mut texts, &LinesChars, &settings).unwrap();
    assert_eq!(sorted.phases[2].tau, 0, "phase 2 places every hint");
    assert_eq!(sorted.phases.last().unwrap().tau, 0, "barriers hold");
    let hints: Vec<u64> = sorted
        .order
        .iter()
        .map(|&i| snapshots[i].order_hint.unwrap())
        .collect();
    assert!(hints.windows(2).all(|w| w[0] <= w[1]), "{hints:?}");
}

#[test]
fn hidden_hints_still_count_in_tau() {
    let (snapshots, mut texts) = history(11, 40, 6, 30);
    let settings = Settings {
        reveal_percent: 0,
        order_hints: true,
        ..Settings::default()
    };
    let sorted = sort(&snapshots, &mut texts, &LinesChars, &settings).unwrap();
    assert_eq!(sorted.phases[2].moves, 0, "no hint is shown");
    assert!(sorted.phases[1].tau < 0, "but tau still sees them");
}

#[test]
fn skipped_phases_are_reported() {
    let (snapshots, mut texts) = history(12, 10, 3, 10);
    let settings = Settings {
        skip: Skip {
            build_time: true,
            containment: true,
            interleaving: true,
        },
        ..Settings::default()
    };
    let sorted = sort(&snapshots, &mut texts, &LinesChars, &settings).unwrap();
    let skipped: Vec<bool> = sorted.phases.iter().map(|p| p.skipped).collect();
    assert_eq!(skipped, [false, true, true, true, true]);
    assert_eq!(sorted.order, (0..10).collect::<Vec<_>>(), "identity order");
}

#[test]
fn bad_inputs_are_refused() {
    let snap = |id: &str, items: Vec<(FileId, VersionId)>| Snapshot {
        identity: id.into(),
        build_time: 0,
        order_hint: None,
        items,
        producers: Vec::new(),
        states: Default::default(),
    };
    let mut none = Texts(HashMap::new());
    let refused = |snapshots: &[Snapshot], settings: &Settings, none: &mut Texts| {
        sort(snapshots, none, &LinesChars, settings).unwrap_err()
    };
    let ok = Settings::default();
    assert!(matches!(
        refused(&[snap("a", vec![]), snap("a", vec![])], &ok, &mut none),
        Error::DuplicateIdentity(id) if id == "a"
    ));
    assert!(matches!(
        refused(&[snap("a", vec![(1, 0), (1, 1)])], &ok, &mut none),
        Error::DuplicateFile { file: 1, .. }
    ));
    for bad in [
        Settings {
            nom_tries: 0,
            ..Settings::default()
        },
        Settings {
            nom_tries: 3,
            max_tries: 2,
            ..Settings::default()
        },
        Settings {
            reveal_percent: 101,
            ..Settings::default()
        },
    ] {
        assert!(matches!(refused(&[], &bad, &mut none), Error::Settings(_)));
    }
    let many: Vec<Snapshot> = (0..=u16::MAX as usize)
        .map(|i| snap(&format!("{i:05}"), vec![(0, 0)]))
        .collect();
    assert!(matches!(refused(&many, &ok, &mut none), Error::Capacity(_)));
}

/// Spec 0470 S3: a version is fetched when a comparison first needs it. File
/// 0 has two versions in snapshots a year apart, beyond the window: neither
/// is fetched. File 1 has two within it: both are, once each.
#[test]
fn versions_out_of_the_window_are_not_fetched() {
    struct Counting(Texts, HashMap<(FileId, VersionId), usize>);
    impl Contents for Counting {
        fn fetch(&mut self, file: FileId, version: VersionId) -> Result<Vec<u8>, BoxError> {
            *self.1.entry((file, version)).or_default() += 1;
            self.0.fetch(file, version)
        }
    }
    let text = |s: &str| s.as_bytes().to_vec();
    let mut texts = Counting(
        Texts(HashMap::from([
            ((0, 0), text("a\n")),
            ((0, 1), text("a\nb\n")),
            ((1, 0), text("x\n")),
            ((1, 1), text("x\ny\n")),
        ])),
        HashMap::new(),
    );
    let day = 86_400;
    let snapshot = |id: &str, t: i64, items: Vec<(FileId, VersionId)>| Snapshot {
        identity: id.into(),
        build_time: t,
        order_hint: None,
        items,
        producers: Vec::new(),
        states: Default::default(),
    };
    let snapshots = [
        snapshot("a", 0, vec![(0, 0)]),
        snapshot("b", 365 * day, vec![(0, 1)]),
        snapshot("c", 400 * day, vec![(1, 0)]),
        snapshot("d", 401 * day, vec![(1, 1)]),
    ];
    let sorted = sort(&snapshots, &mut texts, &LinesChars, &Settings::default()).unwrap();
    assert_eq!(texts.1.get(&(0, 0)), None, "{:?}", texts.1);
    assert_eq!(texts.1.get(&(0, 1)), None, "{:?}", texts.1);
    assert_eq!(texts.1.get(&(1, 0)), Some(&1), "{:?}", texts.1);
    assert_eq!(texts.1.get(&(1, 1)), Some(&1), "{:?}", texts.1);
    assert_eq!(sorted.order.len(), 4);
}

/// Spec 0539 test 1: each ordered pair of distinct versions of a file is
/// answered once per phase, while the phase still counts every pair of
/// instances it compared, and counts the pairs of versions apart (S5). In
/// our tests the first reuse of an answer asks again (S4): two calls for a
/// reused pair, one for a pair met once.
#[test]
fn each_pair_of_versions_is_compared_once() {
    use std::cell::RefCell;
    /// The calls per ordered pair of versions.
    type Calls = HashMap<(Vec<u8>, Vec<u8>), usize>;
    #[derive(Default)]
    struct Counting(RefCell<Calls>);
    impl Comparator for Counting {
        fn compare(&self, a: &[u8], b: &[u8]) -> Containment {
            *self
                .0
                .borrow_mut()
                .entry((a.to_vec(), b.to_vec()))
                .or_default() += 1;
            LinesChars.compare(a, b)
        }
    }
    let (snapshots, mut texts) = history(7, 40, 3, 12);
    // Pairs of instances of different versions, every one within the window.
    let mut pairs = 0u64;
    for f in 0..3u32 {
        let versions: Vec<VersionId> = snapshots
            .iter()
            .flat_map(|s| s.items.iter().filter(|i| i.0 == f).map(|i| i.1))
            .collect();
        for (i, u) in versions.iter().enumerate() {
            pairs += versions[i + 1..].iter().filter(|v| *v != u).count() as u64;
        }
    }
    let window = std::time::Duration::from_secs(10 * 365 * 86_400);
    for phases in [None, Some(vec![Step::Exact])] {
        let counting = Counting::default();
        let settings = Settings {
            phases,
            window,
            ..Settings::default()
        };
        let sorted = sort(&snapshots, &mut texts, &counting, &settings).unwrap();
        let calls = counting.0.into_inner();
        assert!(calls.values().all(|&n| n == 1 || n == 2), "{calls:?}");
        let phase = sorted.phases.iter().max_by_key(|p| p.comparisons).unwrap();
        assert_eq!(phase.comparisons, pairs);
        assert_eq!(phase.version_pairs, calls.len() as u64);
        assert!(
            phase.version_pairs < pairs,
            "{} of {pairs}",
            phase.version_pairs
        );
    }
}

/// Spec 0539 test 4 (S4): a comparator whose answer changes for the same
/// two versions is caught on the first reuse.
#[test]
#[should_panic(expected = "must depend on the two versions' bytes only")]
fn a_comparator_answering_twice_differently_is_caught() {
    use std::cell::Cell;
    #[derive(Default)]
    struct Flipping(Cell<bool>);
    impl Comparator for Flipping {
        fn compare(&self, _: &[u8], _: &[u8]) -> Containment {
            self.0.set(!self.0.get());
            if self.0.get() {
                Containment::FirstInSecond
            } else {
                Containment::Incomparable
            }
        }
    }
    let (snapshots, mut texts) = history(7, 40, 3, 12);
    let _ = sort(
        &snapshots,
        &mut texts,
        &Flipping::default(),
        &Settings::default(),
    );
}

/// Spec 0507 test 1 (S4): `score` on the order `sort` returns gives the
/// scores `sort` reports for its last phase, tau included.
#[test]
fn score_of_sorts_result_is_sorts_last_score() {
    for seed in [6, 11, 12] {
        let (snapshots, mut texts) = history(seed, 50, 6, 30);
        let settings = Settings::default();
        let sorted = sort(&snapshots, &mut texts, &LinesChars, &settings).unwrap();
        let ordered: Vec<Snapshot> = sorted.order.iter().map(|&i| snapshots[i].clone()).collect();
        let scored = score(&ordered, &mut texts, &LinesChars, &settings).unwrap();
        let last = sorted.phases.last().unwrap();
        assert_eq!(Some(scored.edge_score), last.edge_score, "seed {seed}");
        assert_eq!(
            Some(scored.interleaving_score),
            last.interleaving_score,
            "seed {seed}"
        );
        assert_eq!(scored.tau, last.tau, "seed {seed}");
        assert_eq!(scored.comparisons, sorted.phases[3].comparisons);
        assert_eq!(scored.signals, sorted.phases[3].signals);
        assert_eq!(scored.snapshots, snapshots.len());
    }
}

/// One file in versions A (`a`) and B (`a`, `b`): x and z hold A, y holds
/// B, all built at once, so every pair is compared.
fn xyz(ids: [&str; 3]) -> (Vec<Snapshot>, Texts) {
    let texts = Texts(HashMap::from([
        ((0, 0), b"a\n".to_vec()),
        ((0, 1), b"a\nb\n".to_vec()),
    ]));
    let snapshot = |id: &str, version| Snapshot {
        identity: id.into(),
        build_time: 0,
        order_hint: None,
        items: vec![(0, version)],
        producers: Vec::new(),
        states: Default::default(),
    };
    let snapshots = vec![
        snapshot(ids[0], 0),
        snapshot(ids[1], 1),
        snapshot(ids[2], 0),
    ];
    (snapshots, texts)
}

/// Spec 0507 test 2, by hand. The pair x, z of equal versions is no edge
/// (spec 0557 F1); A in B gives x → y and z → y.
/// - x, y, z: z after y contradicts z → y, so the edge score is −1; A, B, A
///   is one straddle.
/// - x, z, y: 0, and no straddle.
#[test]
fn score_keeps_the_order_given() {
    let (s, mut texts) = xyz(["x", "y", "z"]);
    let settings = Settings::default();
    let given = score(&s, &mut texts, &LinesChars, &settings).unwrap();
    assert_eq!(
        given,
        Scores {
            snapshots: 3,
            edge_score: -1,
            interleaving_score: -1,
            tau: 0,
            comparisons: 2,
            version_pairs: 2,
            signals: 2,
            unreadable: 0,
        }
    );
    let other = [s[0].clone(), s[2].clone(), s[1].clone()];
    let other = score(&other, &mut texts, &LinesChars, &settings).unwrap();
    assert_eq!((other.edge_score, other.interleaving_score), (0, 0));
}

/// Spec 0507 test 3: built y, z, x a day apart, within the window, the
/// order x, y, z is scored as given, not as phase 1 would sort it.
#[test]
fn score_runs_no_phase_1() {
    let (mut s, mut texts) = xyz(["x", "y", "z"]);
    for (snapshot, day) in s.iter_mut().zip([2, 0, 1]) {
        snapshot.build_time = day * 86_400;
    }
    let scored = score(&s, &mut texts, &LinesChars, &Settings::default()).unwrap();
    assert_eq!((scored.edge_score, scored.interleaving_score), (-1, -1));
}

/// Spec 0557 F1: instances of one version, within the window, add no edge
/// and cost nothing, in any order: the edge score is 0, its optimum.
#[test]
fn equal_versions_add_no_edge() {
    let (s, mut texts) = xyz(["x", "y", "z"]);
    // x and z hold the same version; alone, they are all there is.
    let pair = [s[0].clone(), s[2].clone()];
    let settings = Settings::default();
    for order in [[0, 1], [1, 0]] {
        let given: Vec<_> = order.iter().map(|&i| pair[i].clone()).collect();
        let scored = score(&given, &mut texts, &LinesChars, &settings).unwrap();
        assert_eq!(scored.edge_score, 0, "{order:?}");
        assert_eq!(scored.comparisons, 0, "{order:?}");
    }
    let mut state = state::SortState::load(&pair, settings.reveal_percent).unwrap();
    state
        .build_edges(&mut texts, &LinesChars, settings.window)
        .unwrap();
    assert_eq!(state.edge_count(), 0);
}

/// Spec 0507 test 5: other identities, in another byte order, the same
/// contents in the same order: the same scores.
#[test]
fn score_does_not_depend_on_identities() {
    let settings = Settings::default();
    let (a, mut texts) = xyz(["x", "y", "z"]);
    let (b, _) = xyz(["zz", "m", "a"]);
    let one = score(&a, &mut texts, &LinesChars, &settings).unwrap();
    let two = score(&b, &mut texts, &LinesChars, &settings).unwrap();
    assert_eq!(one, two);
}

/// Spec 0507 S1: two snapshots sharing an identity are refused, as `sort`
/// refuses them.
#[test]
fn score_refuses_a_repeated_identity() {
    let (mut s, mut texts) = xyz(["x", "y", "z"]);
    s[2].identity = "x".into();
    let refused = score(&s, &mut texts, &LinesChars, &Settings::default()).unwrap_err();
    assert!(matches!(refused, Error::DuplicateIdentity(id) if id == "x"));
}

/// Spec 0507 S3: the graph built before phase 1, phases 1 and 2 carry the
/// scores of their order, as phases 3 and 4 do.
#[test]
fn every_phase_is_scored() {
    let (snapshots, mut texts) = history(6, 60, 8, 40);
    let sorted = sort(&snapshots, &mut texts, &LinesChars, &Settings::default()).unwrap();
    for p in &sorted.phases[1..] {
        assert!(p.edge_score.is_some(), "{:?}", p.phase);
        assert!(p.interleaving_score.is_some(), "{:?}", p.phase);
    }
}

// Spec 0510: the phases by name, and a given start.

fn listed(steps: &[Step]) -> Settings {
    Settings {
        phases: Some(steps.to_vec()),
        ..Settings::default()
    }
}

fn run(snapshots: &[Snapshot], texts: &mut Texts, settings: &Settings) -> Sorted {
    sort(snapshots, texts, &LinesChars, settings).unwrap()
}

#[test]
fn the_legacy_list_is_the_legacy_order() {
    let (snapshots, mut texts) = history(21, 40, 6, 30);
    let legacy = run(&snapshots, &mut texts, &Settings::default());
    let list = run(
        &snapshots,
        &mut texts,
        &listed(&[Step::BuildTime, Step::Containment, Step::Interleaving]),
    );
    assert_eq!(list.order, legacy.order);
    let (l, s) = (legacy.phases.last().unwrap(), list.phases.last().unwrap());
    assert_eq!(
        (s.edge_score, s.interleaving_score),
        (l.edge_score, l.interleaving_score)
    );
    // The legacy shape: load, then the four phases, one skipped.
    assert_eq!(legacy.phases.len(), 5);
    assert_eq!(list.phases.len(), 4, "the start, then one report per step");
}

#[test]
fn a_list_without_containment_is_the_skip() {
    let (snapshots, mut texts) = history(22, 40, 6, 30);
    let skip = Settings {
        skip: Skip {
            containment: true,
            ..Skip::default()
        },
        ..Settings::default()
    };
    let skipped = run(&snapshots, &mut texts, &skip);
    let list = run(
        &snapshots,
        &mut texts,
        &listed(&[Step::BuildTime, Step::Interleaving]),
    );
    assert_eq!(list.order, skipped.order);
}

#[test]
fn interleaving_then_containment() {
    let (snapshots, mut texts) = history(23, 40, 6, 30);
    let sorted = run(
        &snapshots,
        &mut texts,
        &listed(&[Step::BuildTime, Step::Interleaving, Step::Containment]),
    );
    let phases: Vec<Phase> = sorted.phases.iter().map(|p| p.phase).collect();
    assert_eq!(
        phases,
        [
            Phase::Load,
            Phase::BuildTime,
            Phase::Interleaving,
            Phase::Containment
        ]
    );
    for p in &sorted.phases {
        assert!(!p.skipped);
        assert!(
            p.edge_score.is_some() && p.interleaving_score.is_some(),
            "{p:?}"
        );
    }
    // Each score is the one of the order its step left.
    let last = sorted.phases.last().unwrap();
    let scores = score_order(&snapshots, &mut texts, &sorted.order);
    assert_eq!(last.edge_score, Some(scores.edge_score));
    assert_eq!(last.interleaving_score, Some(scores.interleaving_score));
}

/// `score` of `order`, the snapshots passed in that order.
fn score_order(snapshots: &[Snapshot], texts: &mut Texts, order: &[usize]) -> Scores {
    let in_order: Vec<Snapshot> = order.iter().map(|&i| snapshots[i].clone()).collect();
    score(&in_order, texts, &LinesChars, &Settings::default()).unwrap()
}

#[test]
fn a_repeated_step_runs_again() {
    let (snapshots, mut texts) = history(24, 40, 6, 30);
    let sorted = run(
        &snapshots,
        &mut texts,
        &listed(&[Step::Containment, Step::Interleaving, Step::Containment]),
    );
    assert_eq!(sorted.phases.len(), 4);
    let (first, again) = (&sorted.phases[1], &sorted.phases[3]);
    assert_eq!(
        (first.phase, again.phase),
        (Phase::Containment, Phase::Containment)
    );
    assert!(first.comparisons > 0);
    assert_eq!(again.comparisons, 0, "the graph is built once");
}

/// `n` snapshots holding one file at one version: no move improves either
/// score, and nothing but its identity separates a snapshot.
fn alike(n: usize) -> (Vec<Snapshot>, Texts) {
    let snapshots = (0..n)
        .map(|i| Snapshot {
            identity: format!("s{i:02}"),
            build_time: 0,
            order_hint: None,
            items: vec![(0, 0)],
            producers: Vec::new(),
            states: Default::default(),
        })
        .collect();
    (snapshots, Texts(HashMap::from([((0, 0), b"x\n".to_vec())])))
}

#[test]
fn a_given_start_is_kept_without_build_time() {
    let (snapshots, mut texts) = alike(8);
    let start = vec![3, 7, 0, 5, 1, 6, 2, 4];
    let settings = Settings {
        start: Some(start.clone()),
        ..listed(&[Step::Interleaving, Step::Containment])
    };
    let sorted = run(&snapshots, &mut texts, &settings);
    assert_eq!(sorted.order, start);
    assert!(sorted.phases[0].given_start);
}

#[test]
fn an_empty_list_returns_the_start() {
    let (snapshots, mut texts) = history(25, 20, 4, 20);
    let start: Vec<usize> = (0..20).rev().collect();
    let settings = Settings {
        start: Some(start.clone()),
        ..listed(&[])
    };
    let sorted = run(&snapshots, &mut texts, &settings);
    assert_eq!(sorted.order, start);
    assert_eq!(sorted.phases.len(), 1, "the starting order's report alone");
    assert!(sorted.phases[0].given_start);
}

#[test]
fn two_starts_two_tie_orders() {
    // A corpus, and a twin of each snapshot: the same build time and
    // items, another identity. Snapshot i's twin is i + n.
    let (mut snapshots, mut texts) = history(26, 20, 5, 20);
    let n = snapshots.len();
    let twins: Vec<Snapshot> = snapshots
        .iter()
        .map(|s| Snapshot {
            identity: format!("twin-{}", s.identity),
            ..s.clone()
        })
        .collect();
    snapshots.extend(twins);
    let twin = |i: usize| if i < n { i + n } else { i - n };
    let mut rng = Rng(27);
    let mut start: Vec<usize> = (0..2 * n).collect();
    for i in (1..start.len()).rev() {
        start.swap(i, rng.below(i as u64 + 1) as usize);
    }
    let exchanged: Vec<usize> = start.iter().map(|&i| twin(i)).collect();
    let steps = [Step::BuildTime, Step::Containment, Step::Interleaving];
    let from = |start: &[usize], texts: &mut Texts| {
        let settings = Settings {
            start: Some(start.to_vec()),
            ..listed(&steps)
        };
        run(&snapshots, texts, &settings).order
    };
    let a = from(&start, &mut texts);
    let b = from(&exchanged, &mut texts);
    assert_ne!(a, b, "the ties follow the start");
    assert_eq!(b, a.iter().map(|&i| twin(i)).collect::<Vec<_>>());
}

/// Given the same starting order, salted identities and `start` give the
/// same order, snapshot for snapshot: past loading, the sort reads no load
/// index (spec 0510 test 6c). Five undated corpora: the property isn't
/// statistical, and each run makes dozens of moves.
#[test]
fn a_given_start_is_the_same_run_as_salted_identities() {
    for seed in 0..5u64 {
        let (mut snapshots, mut texts) = history(3000 + seed, 40, 6, 30);
        for s in &mut snapshots {
            s.build_time = 0;
        }
        let mut rng = Rng(seed);
        let salted: Vec<Snapshot> = snapshots
            .iter()
            .map(|s| Snapshot {
                identity: format!("{:016x}-{}", rng.next(), s.identity),
                ..s.clone()
            })
            .collect();
        let steps = [Step::Containment, Step::Interleaving];
        // From the load order of the salted identities.
        let salted_run = run(&salted, &mut texts, &listed(&steps));
        // That order, given as the start of the original identities.
        let mut start: Vec<usize> = (0..salted.len()).collect();
        start.sort_by(|&i, &j| salted[i].identity.cmp(&salted[j].identity));
        let settings = Settings {
            start: Some(start),
            ..listed(&steps)
        };
        let started = run(&snapshots, &mut texts, &settings);
        assert!(
            salted_run.phases.iter().skip(1).any(|p| p.moves > 0),
            "seed {seed}: the search must move something"
        );
        assert_eq!(started.order, salted_run.order, "seed {seed}");
    }
}

#[test]
fn build_time_breaks_ties_by_the_start() {
    let (snapshots, mut texts) = alike(8);
    let start = vec![6, 2, 7, 0, 4, 1, 5, 3];
    let settings = Settings {
        start: Some(start.clone()),
        ..listed(&[Step::BuildTime])
    };
    let sorted = run(&snapshots, &mut texts, &settings);
    assert_eq!(sorted.order, start);
    assert_eq!(sorted.phases[1].moves, 0, "counted against the start");
}

#[test]
fn hints_bind_only_the_steps_after_them() {
    let (mut snapshots, mut texts) = history(10, 40, 6, 30);
    for s in &mut snapshots {
        s.build_time = 0;
    }
    let hints_of = |order: &[usize]| -> Vec<u64> {
        order
            .iter()
            .map(|&i| snapshots[i].order_hint.unwrap())
            .collect()
    };
    // Hints first: their barriers hold through the searches.
    let bound = run(
        &snapshots,
        &mut texts,
        &listed(&[Step::Hints, Step::Containment, Step::Interleaving]),
    );
    let h = hints_of(&bound.order);
    assert!(h.windows(2).all(|w| w[0] <= w[1]), "{h:?}");
    assert_eq!(bound.phases.last().unwrap().tau, 0);
    // Not listed: no barriers, whatever `order_hints` says.
    let free = run(&snapshots, &mut texts, &listed(&[Step::Interleaving]));
    let ignored = Settings {
        order_hints: true,
        ..listed(&[Step::Interleaving])
    };
    assert_eq!(run(&snapshots, &mut texts, &ignored).order, free.order);
    // Listed after a search: that search ran free, then the placing.
    let after = run(
        &snapshots,
        &mut texts,
        &listed(&[Step::Interleaving, Step::Hints]),
    );
    assert_eq!(after.phases[1].moved, free.phases[1].moved);
    assert_eq!(after.phases[2].phase, Phase::OrderHints);
    assert_eq!(after.phases[2].tau, 0, "the placing puts every hint");
}

#[test]
fn bad_settings_are_refused() {
    let (snapshots, mut texts) = alike(4);
    let refused = |settings: Settings, texts: &mut Texts| {
        matches!(
            sort(&snapshots, texts, &LinesChars, &settings),
            Err(Error::Settings(_))
        )
    };
    for start in [vec![0, 1, 2], vec![0, 1, 2, 2], vec![0, 1, 2, 4]] {
        let settings = Settings {
            start: Some(start.clone()),
            ..Settings::default()
        };
        assert!(refused(settings, &mut texts), "{start:?}");
    }
    let both = Settings {
        skip: Skip {
            interleaving: true,
            ..Skip::default()
        },
        ..listed(&[Step::BuildTime])
    };
    assert!(refused(both, &mut texts));
}

#[test]
fn score_edges_reports_the_edge_score() {
    let (snapshots, mut texts) = history(28, 30, 5, 20);
    let steps = [Step::BuildTime, Step::Interleaving];
    let without = run(&snapshots, &mut texts, &listed(&steps));
    assert!(without.phases.iter().all(|p| p.edge_score.is_none()));
    let with = Settings {
        score_edges: true,
        ..listed(&steps)
    };
    let with = run(&snapshots, &mut texts, &with);
    assert!(with.phases.iter().all(|p| p.edge_score.is_some()));
    assert_eq!(with.order, without.order, "the graph only reports");
}

// Spec 0511: phase 2 keeps its promise.

/// The number of adjacent pairs out of hint order among the revealed
/// snapshots of `order`.
fn descents(order: &[usize], snapshots: &[Snapshot], reveal_percent: u8) -> usize {
    let shown: Vec<u64> = order
        .iter()
        .filter(|&&i| state::revealed(&snapshots[i].identity, reveal_percent))
        .map(|&i| snapshots[i].order_hint.unwrap())
        .collect();
    shown.windows(2).filter(|w| w[0] > w[1]).count()
}

#[test]
fn phase_2_always_sorts_the_revealed() {
    for seed in 0..200u64 {
        let (snapshots, mut texts) = history(1000 + seed, 40, 6, 30);
        // After the dates, as in the legacy order.
        let settings = Settings {
            order_hints: true,
            ..Settings::default()
        };
        let s = run(&snapshots, &mut texts, &settings);
        assert_eq!(s.phases[2].tau, 0, "seed {seed}: after the dates");
        assert_eq!(s.phases.last().unwrap().tau, 0, "seed {seed}: barriers");
        // From the load order.
        let mut blank = snapshots.clone();
        for x in &mut blank {
            x.build_time = 0;
        }
        let s = run(&blank, &mut texts, &listed(&[Step::Hints]));
        assert_eq!(
            descents(&s.order, &blank, 100),
            0,
            "seed {seed}: load order"
        );
        // From a random start, half the hints revealed.
        let mut rng = Rng(seed);
        let mut start: Vec<usize> = (0..40).collect();
        for i in (1..40).rev() {
            start.swap(i, rng.below(i as u64 + 1) as usize);
        }
        let settings = Settings {
            start: Some(start),
            reveal_percent: 50,
            ..listed(&[Step::Hints])
        };
        let s = run(&snapshots, &mut texts, &settings);
        assert_eq!(
            descents(&s.order, &snapshots, 50),
            0,
            "seed {seed}: random start"
        );
    }
}

/// Each group of one revealed hint in one piece, and the snapshots without
/// a revealed hint in their starting relative order (spec 0511 S1, S2),
/// on 200 corpora from random starts, half the hints revealed.
#[test]
fn groups_end_whole_and_the_others_keep_their_order() {
    for seed in 0..200u64 {
        let (snapshots, mut texts) = history(2000 + seed, 40, 6, 30);
        let mut rng = Rng(seed);
        let mut start: Vec<usize> = (0..40).collect();
        for i in (1..40).rev() {
            start.swap(i, rng.below(i as u64 + 1) as usize);
        }
        let settings = Settings {
            start: Some(start.clone()),
            reveal_percent: 50,
            ..listed(&[Step::Hints])
        };
        let s = run(&snapshots, &mut texts, &settings);
        let shown = |i: usize| state::revealed(&snapshots[i].identity, 50);
        // Whole groups: a hint never comes back after another.
        let mut seen = std::collections::HashSet::new();
        let mut last = None;
        for &i in s.order.iter().filter(|&&i| shown(i)) {
            let h = snapshots[i].order_hint.unwrap();
            if last != Some(h) {
                assert!(seen.insert(h), "seed {seed}: group {h} split");
                last = Some(h);
            }
        }
        let positions: Vec<usize> = s
            .order
            .iter()
            .enumerate()
            .filter(|&(_, &i)| shown(i))
            .map(|(p, _)| p)
            .collect();
        for h in &seen {
            let at: Vec<usize> = positions
                .iter()
                .copied()
                .filter(|&p| snapshots[s.order[p]].order_hint == Some(*h))
                .collect();
            assert!(
                at.windows(2).all(|w| w[1] == w[0] + 1),
                "seed {seed}: group {h} not consecutive: {at:?}"
            );
        }
        // The others in their starting order.
        let others = |order: &[usize]| -> Vec<usize> {
            order.iter().copied().filter(|&i| !shown(i)).collect()
        };
        assert_eq!(others(&s.order), others(&start), "seed {seed}");
    }
}

// Spec 0516: the exact phase.

/// A snapshot for the exact phase's tests: every one built at the same
/// time, so the window never excludes a pair.
fn exact_snap(id: &str, items: &[(FileId, VersionId)], producers: &[&str]) -> Snapshot {
    Snapshot {
        identity: id.to_string(),
        build_time: 0,
        order_hint: None,
        items: items.to_vec(),
        producers: producers.iter().map(|p| p.to_string()).collect(),
        states: Default::default(),
    }
}

/// File `f`'s versions: version `v` is `v + 1` lines, each version a prefix
/// of the next, so a lower version is contained in a higher one.
fn growing(files: &[FileId], versions: u32) -> Texts {
    let mut texts = HashMap::new();
    for &f in files {
        for v in 0..versions {
            let text: String = (0..=v).map(|l| format!("file {f} line {l}\n")).collect();
            texts.insert((f, v), text.into_bytes());
        }
    }
    Texts(texts)
}

fn exact_run(
    snapshots: &[Snapshot],
    texts: &mut Texts,
    settings: Settings,
) -> (Vec<String>, ExactReport) {
    let sorted = run(snapshots, texts, &settings);
    let order = sorted
        .order
        .iter()
        .map(|&i| snapshots[i].identity.clone())
        .collect();
    let report = sorted.phases.last().unwrap().exact.clone().unwrap();
    (order, report)
}

fn exact_settings(start: Vec<usize>) -> Settings {
    Settings {
        start: Some(start),
        ..listed(&[Step::Exact])
    }
}

#[test]
fn exact_arrows_per_pair() {
    // a-b: two files agree, a older. b-c: one file each way. a-c: one
    // version shared, no verdict.
    let snapshots = [
        exact_snap("a", &[(0, 0), (1, 0), (4, 0)], &[]),
        exact_snap("b", &[(0, 1), (1, 1), (2, 1), (3, 0)], &[]),
        exact_snap("c", &[(2, 0), (3, 1), (4, 0)], &[]),
    ];
    let mut texts = growing(&[0, 1, 2, 3, 4], 2);
    let (order, report) = exact_run(&snapshots, &mut texts, exact_settings(vec![2, 1, 0]));
    assert_eq!(report.arrows, 1);
    assert_eq!(report.pairs_both_ways, 1);
    assert_eq!(report.dropped, 0);
    // c has no arrow: it keeps its place, first; then a before b.
    assert_eq!(order, ["c", "a", "b"]);
    assert_eq!(report.placed_by_arrow, [true, true, false]);
    assert_eq!(report.unit_pairs, 3);
    assert_eq!(report.unit_pairs_ordered, 1);
}

/// `exact_arrows_per_pair`'s corpus, with a file 5 whose two versions,
/// in b and c, neither contains the other.
fn verdict_corpus() -> (Vec<Snapshot>, Texts) {
    let snapshots = vec![
        exact_snap("a", &[(0, 0), (1, 0), (4, 0)], &[]),
        exact_snap("b", &[(0, 1), (1, 1), (2, 1), (3, 0), (5, 0)], &[]),
        exact_snap("c", &[(2, 0), (3, 1), (4, 0), (5, 1)], &[]),
    ];
    let mut texts = growing(&[0, 1, 2, 3, 4], 2);
    texts.0.insert((5, 0), b"one\n".to_vec());
    texts.0.insert((5, 1), b"two\n".to_vec());
    (snapshots, texts)
}

fn verdicts_of(scope: VerdictScope) -> Vec<VerdictRecord> {
    let (snapshots, mut texts) = verdict_corpus();
    let settings = Settings {
        exact_verdicts: Some(scope),
        ..exact_settings(vec![2, 1, 0])
    };
    let (_, report) = exact_run(&snapshots, &mut texts, settings);
    let mut list = report.verdict_list;
    list.sort_by_key(|v| (v.a, v.b, v.file));
    list
}

#[test]
fn verdict_list_keeps_pairs_both_ways() {
    // a-b: two files, one way; b-c: one file each way and one
    // incomparable; only b-c is listed, with its three files.
    let v = |file, verdict| VerdictRecord {
        a: 1,
        b: 2,
        file,
        verdict,
    };
    assert_eq!(
        verdicts_of(VerdictScope::BothWays),
        [
            v(2, FileVerdict::BFirst),
            v(3, FileVerdict::AFirst),
            v(5, FileVerdict::Incomparable),
        ]
    );
    // Without the setting, nothing is kept.
    let (snapshots, mut texts) = verdict_corpus();
    let (_, report) = exact_run(&snapshots, &mut texts, exact_settings(vec![2, 1, 0]));
    assert!(report.verdict_list.is_empty());
}

#[test]
fn verdict_list_of_named_pairs() {
    // a-b named (either way round), one way: listed. a-c named: no file
    // of different versions, nothing. b-c not named: left out.
    let v = |file| VerdictRecord {
        a: 0,
        b: 1,
        file,
        verdict: FileVerdict::AFirst,
    };
    assert_eq!(
        verdicts_of(VerdictScope::Pairs(vec![(1, 0), (0, 2)])),
        [v(0), v(1)]
    );
    // A snapshot that isn't there is refused.
    let (snapshots, mut texts) = verdict_corpus();
    let settings = Settings {
        exact_verdicts: Some(VerdictScope::Pairs(vec![(0, 9)])),
        ..exact_settings(vec![2, 1, 0])
    };
    assert!(matches!(
        sort(&snapshots, &mut texts, &LinesChars, &settings),
        Err(Error::Settings(_))
    ));
}

/// A 3-cycle a -> b (support 2), b -> c (2), c -> a (1): files 0 and 1 in
/// a and b, 2 and 3 in b and c, 4 in c and a.
fn three_cycle(ids: [&str; 3], supports: [u32; 3]) -> (Vec<Snapshot>, Texts) {
    let mut a = Vec::new();
    let mut b = Vec::new();
    let mut c = Vec::new();
    let mut next = 0;
    for _ in 0..supports[0] {
        a.push((next, 0));
        b.push((next, 1));
        next += 1;
    }
    for _ in 0..supports[1] {
        b.push((next, 0));
        c.push((next, 1));
        next += 1;
    }
    for _ in 0..supports[2] {
        c.push((next, 0));
        a.push((next, 1));
        next += 1;
    }
    let files: Vec<FileId> = (0..next).collect();
    (
        vec![
            exact_snap(ids[0], &a, &[]),
            exact_snap(ids[1], &b, &[]),
            exact_snap(ids[2], &c, &[]),
        ],
        growing(&files, 2),
    )
}

#[test]
fn exact_breaks_a_cycle_by_its_unique_minimum() {
    let (snapshots, mut texts) = three_cycle(["a", "b", "c"], [2, 2, 1]);
    let (order, report) = exact_run(&snapshots, &mut texts, exact_settings(vec![2, 1, 0]));
    assert_eq!((report.all, report.dropped), (1, 1));
    assert_eq!(report.components[0].rule, Rule::U);
    assert_eq!(order, ["a", "b", "c"]);
}

#[test]
fn exact_ties_never_by_identity() {
    // Equal supports and a cap of 0: every component goes to I, whose
    // greedy step meets a three-way tie. The same roles under other names,
    // in the same incoming order, give the same order of roles.
    let settings = |start| Settings {
        exact_cap: 0,
        ..exact_settings(start)
    };
    let (s1, mut t1) = three_cycle(["a", "b", "c"], [1, 1, 1]);
    let (s2, mut t2) = three_cycle(["z", "y", "x"], [1, 1, 1]);
    let (o1, r1) = exact_run(&s1, &mut t1, settings(vec![1, 2, 0]));
    let (o2, r2) = exact_run(&s2, &mut t2, settings(vec![1, 2, 0]));
    assert_eq!(r1.over_cap, 1);
    assert_eq!(r1.components[0].rule, Rule::I);
    let role = |order: &[String], ids: [&str; 3]| -> Vec<usize> {
        order
            .iter()
            .map(|o| ids.iter().position(|i| i == o).unwrap())
            .collect()
    };
    assert_eq!(role(&o1, ["a", "b", "c"]), role(&o2, ["z", "y", "x"]));
    assert_eq!(r1.dropped, r2.dropped);
}

#[test]
fn exact_hint_order_binds() {
    // Containment says b before a; the hints say a (1) before b (2).
    let mut snapshots = [
        exact_snap("a", &[(0, 1)], &[]),
        exact_snap("b", &[(0, 0)], &[]),
    ];
    snapshots[0].order_hint = Some(1);
    snapshots[1].order_hint = Some(2);
    let mut texts = growing(&[0], 2);
    let settings = Settings {
        start: Some(vec![1, 0]),
        ..listed(&[Step::Hints, Step::Exact])
    };
    let (order, report) = exact_run(&snapshots, &mut texts, settings);
    assert_eq!(order, ["a", "b"]);
    assert_eq!(report.fixed_arrows, 1);
    // The containment arrow b -> a closes a cycle with the fixed a -> b,
    // and only it can be dropped.
    assert_eq!(report.dropped, 1);
}

#[test]
fn exact_blocks_are_units() {
    // a and b share a hint: one block. Their containment runs against the
    // block's order; the block stays whole and in its order.
    let mut snapshots = [
        exact_snap("a", &[(0, 1)], &[]),
        exact_snap("b", &[(0, 0), (1, 0)], &[]),
        exact_snap("c", &[(1, 1)], &[]),
    ];
    snapshots[0].order_hint = Some(1);
    snapshots[1].order_hint = Some(1);
    let mut texts = growing(&[0, 1], 2);
    let hints_only = Settings {
        start: Some(vec![0, 2, 1]),
        ..listed(&[Step::Hints])
    };
    let after_hints: Vec<String> = run(&snapshots, &mut texts, &hints_only)
        .order
        .iter()
        .map(|&i| snapshots[i].identity.clone())
        .collect();
    let settings = Settings {
        start: Some(vec![0, 2, 1]),
        ..listed(&[Step::Hints, Step::Exact])
    };
    let (order, report) = exact_run(&snapshots, &mut texts, settings);
    let block: Vec<&String> = after_hints.iter().filter(|i| *i != "c").collect();
    let pos = |id: &str| order.iter().position(|o| o == id).unwrap();
    assert_eq!(pos(block[1]), pos(block[0]) + 1, "{order:?}");
    assert_eq!(report.block_verdicts_against, u64::from(block[0] == "a"));
    // The block's file 1 is older than c's: the block before c.
    assert!(pos("c") > pos("a") && pos("c") > pos("b"), "{order:?}");
}

#[test]
fn exact_producers_separate() {
    let pair = |pa: &[&str], pb: &[&str]| {
        let snapshots = [
            exact_snap("a", &[(0, 0)], pa),
            exact_snap("b", &[(0, 1)], pb),
        ];
        let mut texts = growing(&[0], 2);
        let settings = Settings {
            separate_producers: true,
            ..exact_settings(vec![1, 0])
        };
        exact_run(&snapshots, &mut texts, settings).1.arrows
    };
    assert_eq!(pair(&["p"], &["q"]), 0);
    assert_eq!(pair(&["p", "q"], &["q"]), 1);
    assert_eq!(pair(&[], &["q"]), 1);
}

#[test]
fn exact_ties_by_incoming_order() {
    // No shared file: no arrow; the incoming order stands.
    let snapshots = [
        exact_snap("a", &[(0, 0)], &[]),
        exact_snap("b", &[(1, 0)], &[]),
        exact_snap("c", &[(2, 0)], &[]),
    ];
    let mut texts = growing(&[0, 1, 2], 1);
    let (order, report) = exact_run(&snapshots, &mut texts, exact_settings(vec![2, 0, 1]));
    assert_eq!(order, ["c", "a", "b"]);
    assert_eq!(report.placed_by_arrow, [false, false, false]);
}

#[test]
fn exact_put_back_rule() {
    use crate::minimum::Arrow;
    // A 3-cycle, supports 3, 1, 1: G drops the weakest, ties by rank (the
    // tail's 1 before 2); nothing can be put back.
    let arrows = [
        Arrow::new(0, 1, 3),
        Arrow::new(1, 2, 1),
        Arrow::new(2, 0, 1),
    ];
    assert_eq!(crate::exact::put_back_rule(&arrows, &[0, 1, 2]), vec![1]);
    assert_eq!(crate::exact::put_back_rule(&arrows, &[0, 2, 1]), vec![2]);
}

// Spec 0517: dominance arrows in the exact phase.

fn dom_snap(id: &str, items: &[(FileId, VersionId)], deps: &[(u32, u32)]) -> Snapshot {
    Snapshot {
        states: States {
            deps: deps.to_vec(),
            pins: Vec::new(),
            producers: Vec::new(),
        },
        ..exact_snap(id, items, &[])
    }
}

fn with_sources(start: Vec<usize>, containment: bool, deps: bool) -> Settings {
    Settings {
        sources: Sources {
            containment,
            deps,
            pins: false,
        },
        ..exact_settings(start)
    }
}

#[test]
fn dominance_verdicts() {
    // a -> b on one module of two; a and c equal; d and e disagree.
    let snapshots = [
        dom_snap("a", &[], &[(0, 0), (1, 0)]),
        dom_snap("b", &[], &[(0, 1), (1, 0)]),
        dom_snap("c", &[], &[(0, 0)]),
        dom_snap("d", &[], &[(2, 2), (3, 0)]),
        dom_snap("e", &[], &[(2, 1), (3, 1)]),
    ];
    let mut texts = growing(&[], 0);
    let (order, report) = exact_run(
        &snapshots,
        &mut texts,
        with_sources(vec![1, 0, 2, 3, 4], false, true),
    );
    let d = report.dominance.unwrap();
    // a-b, and c-b (c's module 0 older than b's): two arrows of support 1.
    assert_eq!((d.built, d.by_support), (2, [2, 0, 0]));
    assert_eq!(d.pairs_both_ways, 1);
    let pos = |id: &str| order.iter().position(|o| o == id).unwrap();
    assert!(pos("a") < pos("b") && pos("c") < pos("b"), "{order:?}");
    // d and e: no arrow, so the incoming order stands.
    assert!(pos("d") < pos("e"), "{order:?}");
}

#[test]
fn dominance_wins_a_contradiction() {
    // Containment, three files: b before a. Dominance, one module: a
    // before b. Dominance is fixed; containment's arrow drops.
    let snapshots = [
        dom_snap("a", &[(0, 1), (1, 1), (2, 1)], &[(0, 0)]),
        dom_snap("b", &[(0, 0), (1, 0), (2, 0)], &[(0, 1)]),
    ];
    let mut texts = growing(&[0, 1, 2], 2);
    let (order, report) = exact_run(&snapshots, &mut texts, with_sources(vec![1, 0], true, true));
    assert_eq!(order, ["a", "b"]);
    let d = report.dominance.unwrap();
    assert_eq!((d.contradict, d.agree), (1, 0));
    assert_eq!(d.contradictions_by_support, [1, 0, 0]);
    assert_eq!(d.files_overruled_by_support, [3, 0, 0]);
    assert_eq!(report.dropped, 1);
    assert_eq!(report.components[0].stage, 2);
}

#[test]
fn a_dominance_cycle_is_broken_in_stage_1() {
    // a -> b (2 modules), b -> c (2), c -> a (1): the unique minimum drops
    // c -> a, in stage 1.
    let snapshots = [
        dom_snap("a", &[], &[(0, 0), (2, 1), (3, 0)]),
        dom_snap("b", &[], &[(0, 1), (1, 0), (3, 1), (4, 0)]),
        dom_snap("c", &[], &[(1, 1), (2, 0), (4, 1)]),
    ];
    let mut texts = growing(&[], 0);
    let (order, report) = exact_run(
        &snapshots,
        &mut texts,
        with_sources(vec![2, 1, 0], false, true),
    );
    assert_eq!(order, ["a", "b", "c"]);
    let d = report.dominance.unwrap();
    assert_eq!(d.dropped, 1);
    assert_eq!(report.components[0].stage, 1);
    assert_eq!(report.components[0].rule, Rule::U);
}

#[test]
fn hint_order_overrules_dominance() {
    // The hints say a (1) before b (2); dominance says b before a.
    let mut snapshots = [dom_snap("a", &[], &[(0, 1)]), dom_snap("b", &[], &[(0, 0)])];
    snapshots[0].order_hint = Some(1);
    snapshots[1].order_hint = Some(2);
    let mut texts = growing(&[], 0);
    let settings = Settings {
        start: Some(vec![1, 0]),
        sources: Sources {
            containment: false,
            deps: true,
            pins: false,
        },
        ..listed(&[Step::Hints, Step::Exact])
    };
    let (order, report) = exact_run(&snapshots, &mut texts, settings);
    assert_eq!(order, ["a", "b"]);
    let d = report.dominance.unwrap();
    assert_eq!((d.dropped, d.dropped_against_hints), (1, 1));
}

#[test]
fn sources_select() {
    // Containment: a before b. Dominance: b before a.
    let snapshots = [
        dom_snap("a", &[(0, 0)], &[(0, 1)]),
        dom_snap("b", &[(0, 1)], &[(0, 0)]),
    ];
    let run_with = |containment, deps| {
        let mut texts = growing(&[0], 2);
        exact_run(
            &snapshots,
            &mut texts,
            with_sources(vec![0, 1], containment, deps),
        )
        .0
    };
    assert_eq!(run_with(true, false), ["a", "b"]);
    assert_eq!(run_with(false, true), ["b", "a"]);
    assert_eq!(run_with(true, true), ["b", "a"]);
}

#[test]
fn producers_cut_containment_only() {
    // Containment and dominance both say a before b; the producers differ.
    let mut snapshots = [
        dom_snap("a", &[(0, 0)], &[(0, 0)]),
        dom_snap("b", &[(0, 1)], &[(0, 1)]),
    ];
    snapshots[0].producers = vec!["p".into()];
    snapshots[1].producers = vec!["q".into()];
    let mut texts = growing(&[0], 2);
    let settings = Settings {
        separate_producers: true,
        ..with_sources(vec![1, 0], true, true)
    };
    let (order, report) = exact_run(&snapshots, &mut texts, settings);
    assert_eq!(order, ["a", "b"]);
    assert_eq!(report.arrows, 0, "containment cut");
    // The containment producers aren't dominance's (S19): with no
    // dominance producers, the verdict is taken.
    let d = report.dominance.unwrap();
    assert_eq!((d.built, d.between_producers), (1, 0));
}

#[test]
fn dominance_only_within_a_producer() {
    // a (producer p), b (q), c (unknown): each module rank one higher.
    // a-b: known and different, no verdict, counted; a-c, b-c: verdicts.
    let mut snapshots = [
        dom_snap("a", &[], &[(0, 0)]),
        dom_snap("b", &[], &[(0, 1)]),
        dom_snap("c", &[], &[(0, 2)]),
    ];
    snapshots[0].states.producers = vec!["p".into()];
    snapshots[1].states.producers = vec!["q".into()];
    let mut texts = growing(&[], 0);
    let (order, report) = exact_run(
        &snapshots,
        &mut texts,
        with_sources(vec![1, 0, 2], false, true),
    );
    let d = report.dominance.unwrap();
    assert_eq!((d.built, d.between_producers), (2, 1));
    // b and a stay in their incoming order; c after both.
    assert_eq!(order, ["b", "a", "c"]);
    // Intersecting sets are one producer.
    snapshots[0].states.producers = vec!["p".into(), "r".into()];
    snapshots[1].states.producers = vec!["q".into(), "r".into()];
    let (_, report) = exact_run(
        &snapshots,
        &mut texts,
        with_sources(vec![1, 0, 2], false, true),
    );
    let d = report.dominance.unwrap();
    assert_eq!((d.built, d.between_producers), (3, 0));
}

#[test]
fn pins_and_deps_disagreeing_on_a_module_are_left_out() {
    let mut snapshots = [dom_snap("a", &[], &[(0, 0)]), dom_snap("b", &[], &[(0, 1)])];
    snapshots[0].states.pins = vec![(0, 2)];
    let mut texts = growing(&[], 0);
    let settings = Settings {
        sources: Sources {
            containment: false,
            deps: true,
            pins: true,
        },
        ..exact_settings(vec![1, 0])
    };
    let (order, report) = exact_run(&snapshots, &mut texts, settings);
    let d = report.dominance.unwrap();
    assert_eq!((d.left_out_between_sources, d.built), (1, 0));
    assert_eq!(order, ["b", "a"]);
}

#[test]
fn the_arrow_list_records_each_fate() {
    let snapshots = [
        dom_snap("a", &[(0, 1), (1, 1), (2, 1)], &[(0, 0)]),
        dom_snap("b", &[(0, 0), (1, 0), (2, 0)], &[(0, 1)]),
    ];
    let mut texts = growing(&[0, 1, 2], 2);
    let settings = Settings {
        exact_arrows: true,
        ..with_sources(vec![1, 0], true, true)
    };
    let (_, report) = exact_run(&snapshots, &mut texts, settings);
    assert_eq!(
        report.arrow_list,
        [
            ArrowRecord {
                from: vec![0],
                to: vec![1],
                source: ArrowSource::Dominance,
                support: 1,
                status: ArrowStatus::Kept,
                contradicted: true,
            },
            ArrowRecord {
                from: vec![1],
                to: vec![0],
                source: ArrowSource::Containment,
                support: 3,
                status: ArrowStatus::Dropped(2),
                contradicted: true,
            },
        ]
    );
}

#[test]
fn lopsided_classes() {
    let mut l = Lopsided::default();
    l.add(1, 99); // 1 %, one file
    l.add(3, 47); // 6 %
    l.add(20, 80); // 20 %
    l.add(1, 1); // 50 %, one file
    assert_eq!(l.pairs, [1, 2, 1]);
    assert_eq!(l.single, [1, 0, 1]);
}

/// Containment: a before b and b before c. One pair both ways: c-d, three
/// files to one. Every build time 0.
fn against_corpus() -> [Snapshot; 4] {
    [
        exact_snap("a", &[(0, 0)], &[]),
        exact_snap("b", &[(0, 1), (1, 0)], &[]),
        exact_snap("c", &[(1, 1), (2, 0), (3, 0), (4, 0), (5, 1)], &[]),
        exact_snap("d", &[(2, 1), (3, 1), (4, 1), (5, 0)], &[]),
    ]
}

#[test]
fn ties_are_counted_apart() {
    // One build time for all: the incoming order is only a tie order, so
    // nothing is against it, and everything is on a tie (S16).
    let mut texts = growing(&[0, 1, 2, 3, 4, 5], 2);
    let (_, report) = exact_run(
        &against_corpus(),
        &mut texts,
        exact_settings(vec![2, 1, 0, 3]),
    );
    assert_eq!(
        report.against,
        Against {
            on_tie_built: 2,
            on_tie_kept: 2,
            ..Against::default()
        }
    );
    assert_eq!(
        (
            report.unit_pairs_ordered,
            report.unit_pairs_ordered_against,
            report.unit_pairs_ordered_on_tie
        ),
        (3, 0, 3)
    );
}

#[test]
fn counts_against_the_incoming_order() {
    // The incoming order is c, b, a; build times all different.
    let mut snapshots = against_corpus();
    for (i, s) in snapshots.iter_mut().enumerate() {
        s.build_time = i as i64;
    }
    let mut texts = growing(&[0, 1, 2, 3, 4, 5], 2);
    let (order, report) = exact_run(&snapshots, &mut texts, exact_settings(vec![2, 1, 0, 3]));
    assert_eq!(order, ["a", "b", "c", "d"]);
    // a -> b, b -> c, against the incoming order; both kept. Ordered pairs:
    // a-b, b-c, a-c, all three against it.
    assert_eq!(
        report.against,
        Against {
            built: 2,
            kept: 2,
            ..Against::default()
        }
    );
    assert_eq!(
        (
            report.unit_pairs_ordered,
            report.unit_pairs_ordered_against,
            report.unit_pairs_ordered_on_tie
        ),
        (3, 3, 0)
    );
    assert_eq!(report.lopsided.pairs, [0, 0, 1]);
    assert_eq!(report.lopsided.single, [0, 0, 1]);
}

#[test]
fn incomparable_files_are_counted() {
    // File 0: "a" and "b", neither extends the other. File 1: one grows.
    let snapshots = [
        exact_snap("x", &[(0, 0), (1, 0)], &[]),
        exact_snap("y", &[(0, 1), (1, 1)], &[]),
    ];
    let mut texts = growing(&[1], 2);
    texts.0.insert((0, 0), b"a\n".to_vec());
    texts.0.insert((0, 1), b"b\n".to_vec());
    let sorted = run(&snapshots, &mut texts, &exact_settings(vec![0, 1]));
    let phase = sorted.phases.last().unwrap();
    assert_eq!((phase.comparisons, phase.signals), (2, 1));
    assert_eq!(phase.exact.as_ref().unwrap().incomparable, 1);
}
