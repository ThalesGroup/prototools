// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The highs phase and `add --builds`, end to end (spec 0516 test plan 7,
//! 9 and 10): repositories in temporary directories, the binary run on
//! them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use git_seriate::format::Source;
use git_seriate::history::Producer;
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
fn settle_highs_records_and_reports() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    add(&repo, &["s0", "s1", "s2"]);
    let start = write(tmp.path(), "start.txt", "s2\ns1\ns0\n");
    let out = tmp.path().join("order.txt");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--phase",
            "highs",
            "--highs-limit",
            "10",
            "--highs-cap",
            "8",
            "--start",
            start.to_str().unwrap(),
            "--stats",
            "--order-out",
            out.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert_eq!(order(&repo, "main/default"), ["s0", "s1", "s2"]);
    assert!(err.contains("phase highs:"), "{err}");
    assert!(
        err.contains("placed by an arrow 3, by the tie rule 0"),
        "{err}"
    );
    // No identity on the phase's lines (S7).
    let highs_lines: Vec<&str> = err
        .lines()
        .skip_while(|l| !l.starts_with("phase highs:"))
        .take_while(|l| l.starts_with("phase highs:") || l.starts_with("  "))
        .collect();
    assert!(!highs_lines.is_empty(), "{err}");
    for line in &highs_lines {
        assert!(!line.contains("s0") && !line.contains("s1"), "{line}");
    }
    let message = git(
        &repo,
        &["log", "-1", "--format=%B", "refs/seriate/histories/main"],
    );
    assert!(message.contains("sort phases: highs\n"), "{message}");
    assert!(
        message.contains("sort highs: limit 10 s, cap 8, producers off, sources containment\n"),
        "{message}"
    );
    // The order file: a comment line before each snapshot, and it reads
    // back as an order.
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(
        text,
        "# lineage default\n# highs: by arrow\ns0\n# highs: by arrow\ns1\n# highs: by arrow\ns2\n"
    );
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
            out.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
}

/// A Go input's build record: its `path` line and main module.
fn record(path: &str, main: &str) -> String {
    format!("bin/app:\n  path: {path}\n  main:\n    path: {main}\n    version: v1.0.0\n")
}

#[test]
fn add_builds_and_separate_producers() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    // Two snapshots of one file, a line apart: an arrow, unless their
    // producers differ.
    for (i, (id, main)) in [("a", "example.com/x"), ("b", "example.com/y")]
        .iter()
        .enumerate()
    {
        let dir = tmp.path().join(id);
        std::fs::create_dir(&dir).unwrap();
        let text: String = (0..=i).map(|l| format!("line {l}\n")).collect();
        std::fs::write(dir.join("f.txt"), text).unwrap();
        let builds = write(
            tmp.path(),
            &format!("{id}.yaml"),
            &record("example.com/cmd", main),
        );
        let (ok, _, err) = git_seriate(
            &repo,
            &[
                "add",
                "--id",
                id,
                "--build-time",
                &(1_700_000_000 + i as i64 * 86_400).to_string(),
                "--builds",
                builds.to_str().unwrap(),
                dir.to_str().unwrap(),
            ],
        );
        assert!(ok, "{err}");
    }
    let settle = |producers: Option<&str>| {
        let mut args = vec![
            "settle",
            "--into",
            "main",
            "--dry-run",
            "--phase",
            "highs",
            "--stats",
        ];
        if let Some(p) = producers {
            args.extend(["--separate-producers", p]);
        }
        let (ok, _, err) = git_seriate(&repo, &args);
        assert!(ok, "{err}");
        err
    };
    let off = settle(None);
    assert!(
        off.contains("build info: recorded by 2 snapshot(s)"),
        "{off}"
    );
    assert!(off.contains("  arrows 1,"), "{off}");
    // Two main modules: two producers, no arrow.
    let main = settle(Some("main"));
    assert!(main.contains("  arrows 0,"), "{main}");
    assert!(
        main.contains("  producers: 1 arrow(s) removed between different producers; 0 snapshot(s)"),
        "{main}"
    );
    // One command line: one producer, the arrow kept.
    assert!(settle(Some("path")).contains("  arrows 1,"));
}

#[test]
fn producer_definitions() {
    let builds = |records: &[(&str, &str, &str)]| -> BTreeMap<String, serde_yaml::Value> {
        records
            .iter()
            .map(|(origin, path, main)| {
                let value = format!("path: {path}\nmain:\n  path: {main}\n  version: v1.0.0\n");
                (origin.to_string(), serde_yaml::from_str(&value).unwrap())
            })
            .collect()
    };
    let one = builds(&[
        ("x", "example.com/x/cmd/a", "example.com/x/v2"),
        ("y", "example.com/x/cmd/b", "example.com/x"),
    ]);
    assert_eq!(Producer::MainMajor.of(&one), ["example.com/x"]);
    assert_eq!(
        Producer::Main.of(&one),
        ["example.com/x", "example.com/x/v2"]
    );
    assert_eq!(
        Producer::Path.of(&one),
        ["example.com/x/cmd/a", "example.com/x/cmd/b"]
    );
    // v1 and v0 are not major-version suffixes; a record of none gives none.
    let other = builds(&[("x", "p", "example.com/z/v1")]);
    assert_eq!(Producer::MainMajor.of(&other), ["example.com/z/v1"]);
    let mut none = BTreeMap::new();
    none.insert("x".to_string(), serde_yaml::Value::String("none".into()));
    assert!(Producer::Main.of(&none).is_empty());
}

#[test]
fn git_seriate_refuses_dominance_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    add(&repo, &["s0", "s1"]);
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--phase",
            "highs",
            "--highs-sources",
            "containment,deps",
        ],
    );
    assert!(!ok);
    assert!(err.contains("reads no build info or pins"), "{err}");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--phase",
            "highs",
            "--highs-sources",
            "deps,deps",
        ],
    );
    assert!(!ok);
    assert!(err.contains("deps twice"), "{err}");
}

#[test]
fn highs_arrows_out_lists_every_arrow() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    add(&repo, &["s0", "s1", "s2"]);
    let out = tmp.path().join("arrows.tsv");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--dry-run",
            "--phase",
            "highs",
            "--highs-arrows-out",
            out.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    let text = std::fs::read_to_string(&out).unwrap();
    let mut lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[0],
        "# from\tto\tsource\tsupport\tstatus\tcontradicted"
    );
    assert_eq!(lines[1], "# lineage default");
    lines.drain(..2);
    lines.sort_unstable();
    assert_eq!(
        lines,
        [
            "s0\ts1\tcontainment\t1\tkept\t-",
            "s0\ts2\tcontainment\t1\tkept\t-",
            "s1\ts2\tcontainment\t1\tkept\t-",
        ]
    );
}

/// Snapshots `(identity, [(path, text)])`, a day apart, in this order.
fn add_items(repo: &Path, snapshots: &[(&str, &[(&str, &str)])]) {
    let r = gix::open(repo).unwrap();
    for (i, (id, items)) in snapshots.iter().enumerate() {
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
                items: items
                    .iter()
                    .map(|(path, text)| Item {
                        path: path.to_string(),
                        bytes: text.as_bytes().to_vec(),
                        record: Vec::new(),
                        origin: None,
                        registrant: None,
                    })
                    .collect(),
                rejected: Vec::new(),
                record: Vec::new(),
                builds: Default::default(),
            },
        )
        .unwrap();
    }
}

/// p and q: one file each way; r: f.txt grown again.
fn both_ways_repo(root: &Path) -> PathBuf {
    let repo = new_repo(root);
    add_items(
        &repo,
        &[
            ("p", &[("f.txt", "1\n"), ("g.txt", "1\n2\n")]),
            ("q", &[("f.txt", "1\n2\n"), ("g.txt", "1\n")]),
            ("r", &[("f.txt", "1\n2\n3\n")]),
        ],
    );
    repo
}

fn verdict_lines(text: &str) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "# a\tb\tpath\tverdict");
    assert_eq!(lines[1], "# lineage default");
    lines[2..].to_vec()
}

#[test]
fn highs_verdicts_out_writes_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = both_ways_repo(tmp.path());
    let out = tmp.path().join("verdicts.tsv");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--dry-run",
            "--phase",
            "highs",
            "--highs-verdicts-out",
            out.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(
        verdict_lines(&text),
        ["p\tq\tf.txt\ta-first", "p\tq\tg.txt\tb-first"]
    );
}

#[test]
fn highs_verdicts_pairs_restricts() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = both_ways_repo(tmp.path());
    // p-r, and q+zz to r: q-r, and zz-r, which no lineage holds.
    let arrows = write(
        tmp.path(),
        "arrows.tsv",
        "# from\tto\tsource\tsupport\tstatus\tcontradicted\n# lineage default\n\
         p\tr\tcontainment\t1\tkept\t-\nq+zz\tr\tcontainment\t1\tkept\t-\n",
    );
    let out = tmp.path().join("verdicts.tsv");
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--dry-run",
            "--phase",
            "highs",
            "--highs-verdicts-out",
            out.to_str().unwrap(),
            "--highs-verdicts-pairs",
            arrows.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert!(
        err.contains("1 pair(s) of the arrows file not sorted together"),
        "{err}"
    );
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(
        verdict_lines(&text),
        ["p\tr\tf.txt\ta-first", "q\tr\tf.txt\ta-first"]
    );
}
