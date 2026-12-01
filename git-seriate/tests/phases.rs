// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `settle --phase`, `--start` and `--order-out`, end to end (spec 0510
//! test plan 11 to 11b): repositories in temporary directories, the binary
//! run on them.

use std::path::{Path, PathBuf};
use std::process::Command;

use git_seriate::format::Source;
use git_seriate::store::{self, Item, NewSnapshot};

/// No configuration but the repository's.
fn isolated(command: &mut Command, repo: &Path) {
    let home = repo.parent().unwrap();
    command
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("SSH_AUTH_SOCK")
        .env_remove("SSH_ASKPASS")
        .env_remove("SSH_ASKPASS_REQUIRE");
}

fn git_seriate(repo: &Path, args: &[&str]) -> (bool, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_git-seriate"));
    isolated(&mut command, repo);
    let out = command.arg("-C").arg(repo).args(args).output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn git(repo: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    isolated(&mut command, repo);
    let out = command.arg("-C").arg(repo).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn new_repo(root: &Path) -> PathBuf {
    let repo = root.join("repo.git");
    gix::init_bare(&repo).unwrap();
    repo
}

/// Snapshots `ids`, a day apart in that order, each holding `f.txt` one
/// line longer than the last.
fn add(repo: &Path, ids: &[&str]) {
    let r = gix::open(repo).unwrap();
    let mut text = String::new();
    for (i, id) in ids.iter().enumerate() {
        text.push_str(&format!("line {i}\n"));
        store::add(
            &r,
            NewSnapshot {
                source: Source {
                    identity: id.to_string(),
                    build_time: 1_700_000_000 + i as i64 * 86_400,
                    order_hint: None,
                    group: None,
                    metadata: Vec::new(),
                },
                items: vec![Item {
                    path: "f.txt".into(),
                    bytes: text.clone().into_bytes(),
                    record: Vec::new(),
                    origin: None,
                    registrant: None,
                }],
                rejected: Vec::new(),
                record: Vec::new(),
                builds: Default::default(),
            },
        )
        .unwrap();
    }
}

/// The snapshots of `branch`, oldest first.
fn order(repo: &Path, branch: &str) -> Vec<String> {
    git(repo, &["log", "--reverse", "--format=%s", branch])
        .lines()
        .map(|s| s.trim_start_matches("Snapshot ").to_string())
        .collect()
}

fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn settle_phase_and_start() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    add(&repo, &["s0", "s1", "s2", "t0", "t1"]);
    let (ok, _, err) = git_seriate(&repo, &["lineage", "set", "b", "t0", "t1"]);
    assert!(ok, "{err}");

    // A snapshot being sorted that the file doesn't name: refused, by name.
    let short = write(tmp.path(), "short.txt", "s2\ns0\nt1\nt0\n");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--phase",
            "none",
            "--start",
            short.to_str().unwrap(),
        ],
    );
    assert!(!ok);
    assert!(
        err.contains("doesn't name 1 snapshot(s)") && err.contains("s1"),
        "{err}"
    );
    // Named twice: refused.
    let twice = write(tmp.path(), "twice.txt", "s2\ns0\ns1\ns0\nt0\nt1\n");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--start",
            twice.to_str().unwrap(),
        ],
    );
    assert!(!ok);
    assert!(err.contains("s0 is named twice"), "{err}");
    // `none` with another phase: refused.
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--phase",
            "none",
            "--phase",
            "build-time",
        ],
    );
    assert!(!ok);
    assert!(err.contains("--phase none"), "{err}");
    assert!(
        git(&repo, &["branch", "--list", "main/*"]).is_empty(),
        "nothing written"
    );

    // Each lineage from its own subsequence; a name not being sorted is
    // counted and ignored.
    let start = write(
        tmp.path(),
        "start.txt",
        "# an order from elsewhere\nt1\ns2\nghost\ns0\nt0\ns1\n",
    );
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--phase",
            "none",
            "--start",
            start.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert!(
        err.contains("1 identit(ies) of the starting order not being sorted"),
        "{err}"
    );
    assert_eq!(order(&repo, "main/default"), ["s2", "s0", "s1"]);
    assert_eq!(order(&repo, "main/b"), ["t1", "t0"]);
}

#[test]
fn settle_order_out_round_trips() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    add(&repo, &["s0", "s1", "s2"]);
    let out = tmp.path().join("out.txt");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--dry-run",
            "--phase",
            "build-time",
            "--phase",
            "interleaving",
            "--order-out",
            out.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "# lineage default\ns0\ns1\ns2\n"
    );
    assert!(
        git(&repo, &["branch", "--list", "main/*"]).is_empty(),
        "a dry run"
    );

    // An order from elsewhere, through --order-out and back.
    let reversed = write(tmp.path(), "reversed.txt", "s2\ns1\ns0\n");
    let again = tmp.path().join("again.txt");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--dry-run",
            "--phase",
            "none",
            "--start",
            reversed.to_str().unwrap(),
            "--order-out",
            again.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert_eq!(
        std::fs::read_to_string(&again).unwrap(),
        "# lineage default\ns2\ns1\ns0\n"
    );
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--phase",
            "none",
            "--start",
            again.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert_eq!(order(&repo, "main/default"), ["s2", "s1", "s0"]);
}

#[test]
fn the_record_says_how_it_was_sorted() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    add(&repo, &["s0", "s1", "s2"]);
    let start = write(tmp.path(), "start.txt", "s1\ns0\ns2\n");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--phase",
            "interleaving",
            "--phase",
            "containment",
            "--start",
            start.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    let record = "refs/seriate/histories/main";
    let first = git(&repo, &["rev-parse", record]);
    let message = git(&repo, &["log", "-1", "--format=%B", record]);
    assert!(
        message.contains("sort phases: interleaving, containment\n"),
        "{message}"
    );
    let digest = message
        .lines()
        .find_map(|l| l.strip_prefix("sort start: given, sha256 "))
        .unwrap_or_else(|| panic!("{message}"));
    assert_eq!(digest.len(), 64);
    assert!(digest.bytes().all(|b| b.is_ascii_hexdigit()));

    // A later default run: its record says nothing of the sort, and the
    // earlier record is its first parent.
    let r = gix::open(&repo).unwrap();
    let mut text = String::new();
    for i in 0..4 {
        text.push_str(&format!("line {i}\n"));
    }
    store::add(
        &r,
        NewSnapshot {
            source: Source {
                identity: "s3".into(),
                build_time: 1_700_000_000 + 3 * 86_400,
                order_hint: None,
                group: None,
                metadata: Vec::new(),
            },
            items: vec![Item {
                path: "f.txt".into(),
                bytes: text.into_bytes(),
                record: Vec::new(),
                origin: None,
                registrant: None,
            }],
            rejected: Vec::new(),
            record: Vec::new(),
            builds: Default::default(),
        },
    )
    .unwrap();
    let (ok, _, err) = git_seriate(&repo, &["settle", "--into", "main"]);
    assert!(ok, "{err}");
    let message = git(&repo, &["log", "-1", "--format=%B", record]);
    assert!(!message.contains("sort "), "{message}");
    assert_eq!(git(&repo, &["rev-parse", &format!("{record}^1")]), first);
}
