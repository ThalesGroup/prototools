// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Backups, one number per operation (spec 0505): every lineage's tip
//! saved under `refs/seriate/backups/<history>/<N>/<lineage>` before an
//! operation moves any lineage branch, `N` one more than the highest the
//! history uses. The expected refs and lines are written by hand.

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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn rev(repo: &Path, name: &str) -> String {
    git(repo, &["rev-parse", name])
}

/// Every backup ref, `<name> <commit>`, one per line, by name.
fn backups(repo: &Path) -> String {
    git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/seriate/backups/",
        ],
    )
}

const DAY: u64 = 86_400;

/// Snapshots of one enum file, `exe0`..`exe3` and `exe2!set@100` (a
/// bundler's set in `exe2`), with `exe0` stated in lineage `other`, then
/// settled into `main`: `main/default` and `main/other`. The history had no
/// lineage before, so that settle saves nothing.
fn two_lineages(root: &Path) -> PathBuf {
    let repo = root.join("toy.git");
    gix::init_bare(&repo).unwrap();
    let full = |n: u64| format!("enum E {{\n  X = {n} [deprecated = true];\n}}\n");
    let snapshots: [(&str, u64, String); 5] = [
        ("exe0", 0, full(0)),
        ("exe1", 1, full(1)),
        ("exe2", 2, full(2)),
        ("exe2!set@100", 2, "enum E {\n  X = 2;\n}\n".into()),
        ("exe3", 3, full(3)),
    ];
    for (n, (id, day, text)) in snapshots.iter().enumerate() {
        let dir = root.join(format!("toy{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("e.proto"), text).unwrap();
        let time = (1_700_000_000 + day * DAY).to_string();
        run(
            &repo,
            &[
                "add",
                "--id",
                id,
                "--build-time",
                &time,
                dir.to_str().unwrap(),
            ],
        );
    }
    run(&repo, &["lineage", "set", "other", "exe0"]);
    let out = run(&repo, &["settle", "--into", "main"]);
    assert!(!out.contains("saved"), "{out}");
    assert_eq!(backups(&repo), "");
    repo
}

/// An empty manual commit on `main/default`, which `compact` drops.
fn note(repo: &Path) {
    let note = git(
        repo,
        &[
            "commit-tree",
            "main/default^{tree}",
            "-p",
            "main/default",
            "-m",
            "A note",
        ],
    );
    git(repo, &["update-ref", "refs/heads/main/default", &note]);
}

fn compact(repo: &Path, extra: &[&str]) -> String {
    let mut args = vec!["compact", "--into", "main", "--cutoff", "2100-01-01"];
    args.extend_from_slice(extra);
    run(repo, &args)
}

/// Test plan 1, 4 and 8: a settle moving `exe2!set@100` from `default` to a
/// new lineage, `bundler`, `other` untouched: one set, every lineage there
/// before in it at its tip before, `bundler` not; the line printed once,
/// the per-lineage lines saying nothing of it.
#[test]
fn one_settle_saves_every_lineage_under_one_number() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = two_lineages(tmp.path());
    let default = rev(&repo, "main/default");
    let other = rev(&repo, "main/other");
    run(&repo, &["lineage", "set", "bundler", "exe2!set@100"]);
    let out = run(&repo, &["settle", "--into", "main"]);
    assert_eq!(
        backups(&repo),
        format!(
            "refs/seriate/backups/main/1/default {default}\n\
             refs/seriate/backups/main/1/other {other}"
        )
    );
    assert_eq!(rev(&repo, "main/other"), other);
    assert_ne!(rev(&repo, "main/default"), default);
    assert_eq!(
        out.matches("previous tips saved as refs/seriate/backups/main/1/*\n")
            .count(),
        1,
        "{out}"
    );
    assert!(!out.contains("previous tip saved"), "{out}");
    // After the per-lineage lines.
    let settled = out.rfind("settled main/").expect("settled lines");
    let saved = out.find("previous tips saved").unwrap();
    assert!(settled < saved, "{out}");
    git(&repo, &["fsck", "--full", "--strict", "--no-dangling"]);
}

/// Test plan 2: the next number is one more than the highest the history
/// uses, not a gap; a component that isn't a number, and another history's
/// sets, count for nothing.
#[test]
fn the_number_follows_the_highest_not_a_gap() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = two_lineages(tmp.path());
    let default = rev(&repo, "main/default");
    for name in [
        "refs/seriate/backups/main/1/default",
        "refs/seriate/backups/main/3/default",
        "refs/seriate/backups/main/x9/default",
        "refs/seriate/backups/elsewhere/7/default",
    ] {
        git(&repo, &["update-ref", name, &default]);
    }
    run(&repo, &["lineage", "set", "bundler", "exe2!set@100"]);
    let out = run(&repo, &["settle", "--into", "main"]);
    assert!(
        out.contains("previous tips saved as refs/seriate/backups/main/4/*\n"),
        "{out}"
    );
    assert_eq!(rev(&repo, "refs/seriate/backups/main/4/default"), default);
}

/// Test plan 3 and 10: `forget` emptying a lineage saves it in the set with
/// the others, its line saying nothing of it; an identity only the set
/// holds then may still be stated.
#[test]
fn an_emptied_lineage_is_in_the_set() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = two_lineages(tmp.path());
    run(&repo, &["lineage", "set", "bundler", "exe2!set@100"]);
    run(&repo, &["settle", "--into", "main"]);
    let default = rev(&repo, "main/default");
    let other = rev(&repo, "main/other");
    let bundler = rev(&repo, "main/bundler");
    let out = run(
        &repo,
        &["forget", "--into", "main", "--reason", "x", "exe2!set@100"],
    );
    assert!(
        out.contains("emptied main/bundler: every snapshot of it forgotten\n"),
        "{out}"
    );
    assert!(
        out.contains("previous tips saved as refs/seriate/backups/main/2/*\n"),
        "{out}"
    );
    assert_eq!(git(&repo, &["branch", "--list", "main/bundler"]), "");
    assert_eq!(rev(&repo, "refs/seriate/backups/main/2/bundler"), bundler);
    assert_eq!(rev(&repo, "refs/seriate/backups/main/2/default"), default);
    assert_eq!(rev(&repo, "refs/seriate/backups/main/2/other"), other);
    assert_eq!(git(&repo, &["branch", "--list", "main/*-*"]), "");

    // Held by no branch and no snapshot now, only by the set.
    let (ok, _, err) = git_seriate(&repo, &["lineage", "set", "again", "exe2!set@100"]);
    assert!(ok, "{err}");
}

/// Test plan 5: an operation that moves no branch writes no set and takes
/// no number.
#[test]
fn an_operation_that_moves_nothing_takes_no_number() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = two_lineages(tmp.path());
    let (ok, out, err) = git_seriate(&repo, &["settle", "--into", "main"]);
    assert!(ok, "{err}");
    assert!(err.contains("nothing new to settle"), "{err}");
    let out = out + &compact(&repo, &[]);
    assert!(!out.contains("saved"), "{out}");
    assert_eq!(backups(&repo), "");
    // The next operation that moves one takes 1.
    run(&repo, &["lineage", "set", "bundler", "exe2!set@100"]);
    let out = run(&repo, &["settle", "--into", "main"]);
    assert!(
        out.contains("previous tips saved as refs/seriate/backups/main/1/*\n"),
        "{out}"
    );
}

/// Test plan 6: `settle`, `forget` and `compact` in a row: sets 1, 2, 3, each
/// the whole history before its operation.
#[test]
fn compact_and_forget_number_as_settle_does() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = two_lineages(tmp.path());
    run(&repo, &["lineage", "set", "bundler", "exe2!set@100"]);
    run(&repo, &["settle", "--into", "main"]);
    // `other`'s only snapshot forgotten: `other` emptied.
    let other = rev(&repo, "main/other");
    let out = run(
        &repo,
        &["forget", "--into", "main", "--reason", "x", "exe0"],
    );
    assert!(
        out.contains("previous tips saved as refs/seriate/backups/main/2/*\n"),
        "{out}"
    );
    assert_eq!(rev(&repo, "refs/seriate/backups/main/2/other"), other);

    note(&repo);
    let default = rev(&repo, "main/default");
    let bundler = rev(&repo, "main/bundler");
    let out = compact(&repo, &[]);
    assert!(out.contains("compacted main/default: dropped 1"), "{out}");
    assert!(!out.contains("previous tip saved"), "{out}");
    assert!(
        out.contains("previous tips saved as refs/seriate/backups/main/3/*\n"),
        "{out}"
    );
    let three: Vec<String> = backups(&repo)
        .lines()
        .filter(|l| l.starts_with("refs/seriate/backups/main/3/"))
        .map(str::to_string)
        .collect();
    assert_eq!(
        three,
        [
            format!("refs/seriate/backups/main/3/bundler {bundler}"),
            format!("refs/seriate/backups/main/3/default {default}"),
        ]
    );
}

/// Test plan 7: a dry run names the number and the lineages, and writes no
/// set, for each of the three commands.
#[test]
fn dry_run_says_the_number_and_the_lineages_and_writes_no_set() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = two_lineages(tmp.path());
    run(&repo, &["lineage", "set", "bundler", "exe2!set@100"]);
    let out = run(&repo, &["settle", "--into", "main", "--dry-run"]);
    assert!(
        out.contains("would save previous tips as refs/seriate/backups/main/1/*: default, other\n"),
        "{out}"
    );
    run(&repo, &["settle", "--into", "main"]);
    let out = run(
        &repo,
        &[
            "forget",
            "--into",
            "main",
            "--reason",
            "x",
            "--dry-run",
            "exe0",
        ],
    );
    assert!(
        out.contains(
            "would save previous tips as refs/seriate/backups/main/2/*: bundler, default, other\n"
        ),
        "{out}"
    );
    note(&repo);
    let out = compact(&repo, &["--dry-run"]);
    assert!(
        out.contains(
            "would save previous tips as refs/seriate/backups/main/2/*: bundler, default, other\n"
        ),
        "{out}"
    );
    // Only the real settle's set.
    assert!(
        backups(&repo)
            .lines()
            .all(|l| l.starts_with("refs/seriate/backups/main/1/")),
        "{}",
        backups(&repo)
    );
}

/// Test plan 9: the record an operation writes names its set; one written
/// with no set doesn't. (A `compact` that only drops a note added by hand
/// takes a set but writes no record: the branch comes back to the tip the
/// record holds.)
#[test]
fn the_record_names_its_set() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = two_lineages(tmp.path());
    let message = |repo: &Path| {
        git(
            repo,
            &["log", "-1", "--format=%B", "refs/seriate/histories/main"],
        )
    };
    assert!(!message(&repo).contains("backups:"), "{}", message(&repo));
    run(&repo, &["lineage", "set", "bundler", "exe2!set@100"]);
    run(&repo, &["settle", "--into", "main"]);
    assert!(
        message(&repo)
            .lines()
            .any(|l| l == "backups: refs/seriate/backups/main/1"),
        "{}",
        message(&repo)
    );
    run(
        &repo,
        &["forget", "--into", "main", "--reason", "x", "exe0"],
    );
    assert!(
        message(&repo)
            .lines()
            .any(|l| l == "backups: refs/seriate/backups/main/2"),
        "{}",
        message(&repo)
    );
}
