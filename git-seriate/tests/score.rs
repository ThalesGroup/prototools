// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `git seriate score` (spec 0507): an order scored as given, with the
//! sort's own code, nothing written. The toy is one file in versions A
//! (`a`) and B (`a`, `b`): `x` and `z` hold A, `y` holds B, all built the
//! same day. Its scores, by hand:
//! - x, y, z: the pair x, z of equal versions is an edge each way, costing
//!   1 in any order, and z after y contradicts z → y: edge score −2; A, B,
//!   A is one straddle: interleaving score −1;
//! - x, z, y: −1, and no straddle.
//!
//! Two pairs of different versions are compared, x–y and z–y, and both
//! ordered.

use std::path::{Path, PathBuf};
use std::process::Command;

fn command(program: &str, repo: &Path) -> Command {
    let mut c = Command::new(program);
    c.arg("-C")
        .arg(repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env("HOME", repo)
        .env("XDG_CONFIG_HOME", repo)
        .env_remove("SSH_AUTH_SOCK")
        .env("GIT_COMMITTER_NAME", "Settler")
        .env("GIT_COMMITTER_EMAIL", "settler@example.com")
        .env("GIT_AUTHOR_NAME", "Settler")
        .env("GIT_AUTHOR_EMAIL", "settler@example.com");
    c
}

fn git_seriate(repo: &Path, args: &[&str]) -> (bool, String, String) {
    let out = command(env!("CARGO_BIN_EXE_git-seriate"), repo)
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// `git seriate ARGS`, which must succeed: its standard output.
fn run(repo: &Path, args: &[&str]) -> String {
    let (ok, out, err) = git_seriate(repo, args);
    assert!(ok, "git seriate {args:?}: {err}");
    out
}

fn git(repo: &Path, args: &[&str]) -> String {
    let out = command("git", repo).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

// x and z hold the same version: no edge between them (spec 0557 F1).
const XYZ: &str = "snapshots=3 edge_score=-1 interleaving_score=-1 tau=0 comparisons=2 signals=2\n";
const XZY: &str = "snapshots=3 edge_score=0 interleaving_score=0 tau=0 comparisons=2 signals=2\n";

/// The toy, its snapshots named by `ids` (A, B, A), added, not settled.
fn toy(root: &Path, ids: [&str; 3]) -> PathBuf {
    let repo = root.join("toy.git");
    gix::init_bare(&repo).unwrap();
    for (n, (id, text)) in ids.iter().zip(["a\n", "a\nb\n", "a\n"]).enumerate() {
        let dir = root.join(format!("toy{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("f.txt"), text).unwrap();
        run(
            &repo,
            &[
                "add",
                "--id",
                id,
                "--build-time",
                "1700000000",
                dir.to_str().unwrap(),
            ],
        );
    }
    repo
}

/// Test 2: the order named is the order scored.
#[test]
fn score_keeps_the_order_given() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = toy(tmp.path(), ["x", "y", "z"]);
    assert_eq!(run(&repo, &["score", "x", "y", "z"]), XYZ);
    assert_eq!(run(&repo, &["score", "x", "z", "y"]), XZY);
}

/// `--from FILE`: one identity per line, blank lines and `#` lines
/// ignored.
#[test]
fn score_from_a_file() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = toy(tmp.path(), ["x", "y", "z"]);
    let order = tmp.path().join("order.txt");
    std::fs::write(&order, "# the known order\nx\n\nz\ny\n").unwrap();
    assert_eq!(
        run(&repo, &["score", "--from", order.to_str().unwrap()]),
        XZY
    );
}

/// Test 5: the same contents under other identities, in another byte
/// order, score the same.
#[test]
fn score_does_not_depend_on_identities() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = toy(tmp.path(), ["zz", "m", "a"]);
    assert_eq!(run(&repo, &["score", "zz", "m", "a"]), XYZ);
}

/// Test 7: the same order scored in two processes prints the same line.
#[test]
fn score_is_deterministic() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = toy(tmp.path(), ["x", "y", "z"]);
    let one = run(&repo, &["score", "y", "x", "z"]);
    let two = run(&repo, &["score", "y", "x", "z"]);
    assert_eq!(one, two);
}

/// The last phase's line of `settle --stats`: its edge and interleaving
/// scores.
fn last_stats(err: &str) -> (String, String) {
    let line = err
        .lines()
        .rfind(|l| l.starts_with("phase 4 interleaving:"))
        .unwrap_or_else(|| panic!("no phase 4 line: {err}"));
    let after = |key: &str| {
        let at = line.find(key).unwrap_or_else(|| panic!("{key}: {line}")) + key.len();
        line[at..]
            .split([';', ','])
            .next()
            .unwrap()
            .trim()
            .to_string()
    };
    (after("edge score "), after("interleaving score "))
}

/// Test 6: `score --into` on a lineage just settled prints the scores
/// `settle --stats` printed for its last phase.
#[test]
fn score_into_equals_settles_last_stats() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = toy(tmp.path(), ["x", "y", "z"]);
    let (ok, _, err) = git_seriate(&repo, &["settle", "--into", "main", "--stats"]);
    assert!(ok, "{err}");
    let (edge, interleaving) = last_stats(&err);
    let out = run(&repo, &["score", "--into", "main"]);
    assert_eq!(
        out,
        format!(
            "main/default snapshots=3 edge_score={edge} interleaving_score={interleaving} tau=0 \
             comparisons=2 signals=2\n"
        )
    );
}

/// Test 8: each lineage's branch scored, one line each; `--lineage`, one.
#[test]
fn score_into_scores_each_lineage() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = toy(tmp.path(), ["x", "y", "z"]);
    run(&repo, &["lineage", "set", "other", "y"]);
    run(&repo, &["settle", "--into", "main"]);
    let out = run(&repo, &["score", "--into", "main"]);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert!(lines[0].starts_with("main/default snapshots=2 "), "{out}");
    assert!(lines[1].starts_with("main/other snapshots=1 "), "{out}");
    let out = run(&repo, &["score", "--into", "main", "--lineage", "other"]);
    assert_eq!(
        out,
        "main/other snapshots=1 edge_score=0 interleaving_score=0 tau=0 comparisons=0 \
         signals=0\n"
    );
}

/// Test 9: an identity that isn't a snapshot, and one named twice, are
/// refused.
#[test]
fn score_refuses_a_non_snapshot_and_a_repeat() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = toy(tmp.path(), ["x", "y", "z"]);
    let (ok, out, err) = git_seriate(&repo, &["score", "x", "nope"]);
    assert!(!ok && out.is_empty(), "{out}");
    assert!(err.contains("\"nope\" is not a snapshot"), "{err}");
    let (ok, out, err) = git_seriate(&repo, &["score", "x", "y", "x"]);
    assert!(!ok && out.is_empty(), "{out}");
    assert!(err.contains("\"x\" is named twice"), "{err}");
}

/// Test 10: refs and objects unchanged, though scoring canonicalizes.
#[test]
fn score_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = toy(tmp.path(), ["x", "y", "z"]);
    run(&repo, &["settle", "--into", "main"]);
    let state = |repo: &Path| {
        (
            git(repo, &["for-each-ref"]),
            git(repo, &["count-objects", "-v"]),
        )
    };
    let before = state(&repo);
    run(&repo, &["score", "x", "z", "y"]);
    run(&repo, &["score", "--into", "main"]);
    assert_eq!(state(&repo), before);
}

/// Test 11: `snapshots=` counts the identities given.
#[test]
fn score_counts_the_snapshots_scored() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = toy(tmp.path(), ["x", "y", "z"]);
    assert!(run(&repo, &["score", "x", "y"]).starts_with("snapshots=2 "));
}
