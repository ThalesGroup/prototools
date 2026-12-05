// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `prune` says what it deletes (spec 0538): a selection required, a dry
//! run, each snapshot marked when no history holds it, the help.

use std::path::{Path, PathBuf};
use std::process::Command;

use git_seriate::cli::Kit;
use git_seriate::commands::{self, render, Prune, PruneOptions};

fn command(program: &str, repo: &Path) -> Command {
    let mut c = Command::new(program);
    c.arg("-C")
        .arg(repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("HOME", repo)
        .env("GIT_COMMITTER_NAME", "Settler")
        .env("GIT_COMMITTER_EMAIL", "settler@example.com");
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

fn add(root: &Path, repo: &Path, id: &str, n: usize) {
    let dir = root.join(format!("d-{id}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), format!("{n}\n")).unwrap();
    let time = (1_700_000_000 + n * 86_400).to_string();
    let (ok, _, err) = git_seriate(
        repo,
        &[
            "add",
            "--id",
            id,
            "--build-time",
            &time,
            dir.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
}

/// s0, s1 settled into `main`, held; s2 added after, held by none.
fn repo(root: &Path) -> PathBuf {
    let repo = root.join("r.git");
    gix::init_bare(&repo).unwrap();
    add(root, &repo, "s0", 0);
    add(root, &repo, "s1", 1);
    let (ok, _, err) = git_seriate(&repo, &["settle", "--into", "main"]);
    assert!(ok, "{err}");
    add(root, &repo, "s2", 2);
    repo
}

fn snapshots(repo: &Path) -> String {
    let out = Command::new("git")
        .args([
            "-C",
            repo.to_str().unwrap(),
            "for-each-ref",
            "--format=%(refname)",
        ])
        .args(["refs/seriate/snapshots/"])
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap()
}

/// Tests 1, 2: a bare `prune` (and `drop`) refused, deleting nothing;
/// `--glob` with `--all` refused by the parser; `--glob` alone as today.
#[test]
fn a_bare_prune_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo(tmp.path());
    let before = snapshots(&repo);
    for args in [&["prune"][..], &["drop"], &["prune", "--record-only"]] {
        let (ok, _, err) = git_seriate(&repo, args);
        assert!(!ok, "{args:?}");
        for word in ["--glob", "--all", "--dry-run", "cannot be rebuilt"] {
            assert!(err.contains(word), "{args:?}: {err}");
        }
        assert_eq!(snapshots(&repo), before);
    }
    let (ok, _, _) = git_seriate(&repo, &["prune", "--glob", "s0", "--all"]);
    assert!(!ok);
    assert_eq!(snapshots(&repo), before);
    let (ok, out, err) = git_seriate(&repo, &["prune", "--glob", "s0"]);
    assert!(ok, "{err}");
    assert_eq!(out, "deleted s0\n");
}

/// Tests 3, 4: the dry run deletes nothing and lists what the real run
/// then deletes; the snapshot no history holds is marked, and counted.
#[test]
fn the_dry_run_lists_what_the_run_deletes_held_or_not() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo(tmp.path());
    let before = snapshots(&repo);
    let (ok, dry, err) = git_seriate(&repo, &["prune", "--all", "--dry-run"]);
    assert!(ok, "{err}");
    assert_eq!(snapshots(&repo), before, "a dry run deletes nothing");
    assert_eq!(
        dry,
        "would delete s0\nwould delete s1\nwould delete s2, held by no history\n\
         1 of the 3 snapshot(s) are held by no history and cannot be rebuilt\n"
    );
    let (ok, real, err) = git_seriate(&repo, &["prune", "--all"]);
    assert!(ok, "{err}");
    assert_eq!(
        real,
        "deleted s0\ndeleted s1\ndeleted s2, held by no history\n\
         1 of the 3 snapshot(s) deleted were held by no history: they cannot be rebuilt\n"
    );
    assert_eq!(snapshots(&repo), "");

    // A glob, and --record-only: nothing deleted, none of them listed.
    let other = tmp.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    let repo = self::repo(&other);
    let (ok, out, _) = git_seriate(&repo, &["prune", "--glob", "s1", "--dry-run"]);
    assert!(ok);
    assert_eq!(out, "would delete s1\n");
    let (ok, out, _) = git_seriate(&repo, &["prune", "--all", "--record-only", "--dry-run"]);
    assert!(ok);
    assert_eq!(out, "");
    assert_eq!(snapshots(&repo).lines().count(), 3);
}

/// Test 5: the library's dry run, its rows those of the real run, and the
/// renderer on both.
#[test]
fn the_library_s_dry_run() {
    std::env::set_var("GIT_COMMITTER_NAME", "Settler");
    std::env::set_var("GIT_COMMITTER_EMAIL", "settler@example.com");
    let tmp = tempfile::tempdir().unwrap();
    let path = repo(tmp.path());
    let r = gix::open(&path).unwrap();
    let kit = Kit::generic();
    let mut dry = PruneOptions::default();
    dry.dry_run = true;
    let would = commands::prune(&r, &kit, Prune::All, &dry).unwrap();
    assert!(would.dry_run);
    assert_eq!(would.held_by_none(), 1);
    let real = commands::prune(&r, &kit, Prune::All, &PruneOptions::default()).unwrap();
    assert_eq!(would.deleted, real.deleted);
    assert!(!real.dry_run);
    let mut text = Vec::new();
    render::prune(&would, &mut text).unwrap();
    assert!(String::from_utf8(text)
        .unwrap()
        .starts_with("would delete s0\n"));
}

/// Test 6: the help says what `prune` selects.
#[test]
fn the_help_says_what_prune_selects() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, out, _) = git_seriate(tmp.path(), &["prune", "--help"]);
    for word in [
        "--glob",
        "--all",
        "held by a history or not",
        "raw forms",
        "--dry-run",
    ] {
        assert!(out.contains(word), "{word}: {out}");
    }
}
