// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The commands as library functions (spec 0536): their outcomes rendered
//! give the binary's text; the refusals moved into them; the statements'
//! origins; the former layout refused; and, this file being outside the
//! crate, the options built from `Default` and set by field (test plan 8).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use git_seriate::cli::Kit;
use git_seriate::commands::{
    self, render, ListOptions, Origin, RootsOptions, SetOptions, SettleOptions,
};
use git_seriate::history::{Cutoff, Start};
use git_seriate::Error;

const SNAPSHOTS: &[&str] = &["s0", "s1", "pkg/s2"];

fn command(program: &str, repo: &Path) -> Command {
    let mut c = Command::new(program);
    c.arg("-C")
        .arg(repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("HOME", repo)
        .env("GIT_COMMITTER_NAME", "Settler")
        .env("GIT_COMMITTER_EMAIL", "settler@example.com")
        .env("GIT_AUTHOR_NAME", "Settler")
        .env("GIT_AUTHOR_EMAIL", "settler@example.com");
    c
}

/// The binary's success, standard output and standard error.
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

fn git(repo: &Path, args: &[&str]) -> String {
    let out = command("git", repo).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A repository holding SNAPSHOTS, `s1` in lineage `other`, settled into
/// `main`; then `s0` stated in `other` too, so that a dry run has a move,
/// and `roots` without `--lineage` leaves `other` out.
fn repo(root: &Path) -> PathBuf {
    let repo = root.join("r.git");
    gix::init_bare(&repo).unwrap();
    for (n, id) in SNAPSHOTS.iter().enumerate() {
        let dir = root.join(format!("d{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), format!("{n}\n")).unwrap();
        let time = (1_700_000_000 + n).to_string();
        let args = ["add", "--id", id, "--build-time", &time];
        let (ok, _, err) = git_seriate(&repo, &[&args[..], &[dir.to_str().unwrap()]].concat());
        assert!(ok, "{err}");
    }
    for args in [
        &["lineage", "set", "other", "s1"][..],
        &["settle", "--into", "main"],
        &["lineage", "set", "other", "s0"],
    ] {
        let (ok, _, err) = git_seriate(&repo, args);
        assert!(ok, "{err}");
    }
    repo
}

fn rendered(f: impl FnOnce(&mut Vec<u8>, &mut Vec<u8>)) -> (String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    f(&mut out, &mut err);
    (
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

/// Test plan 3: each function's outcome, rendered, equals what the binary
/// prints on each stream, on the same repository (dry runs, which write
/// nothing, and roots into two directories).
#[test]
fn renderers_give_the_binary_s_text() {
    let tmp = tempfile::tempdir().unwrap();
    let path = repo(tmp.path());
    let repo = gix::open(&path).unwrap();
    let kit = Kit::generic();

    let mut settle = SettleOptions::default();
    settle.into = Some("main".into());
    settle.cutoff = Cutoff::Off;
    settle.dry_run = true;
    settle.stats = true;
    let outcome = commands::settle(&repo, &kit, &settle).unwrap();
    assert!(!outcome.settled.moved.is_empty(), "{outcome:?}");
    let ours = rendered(|o, e| render::settle(&outcome, o, e).unwrap());
    let (ok, out, err) = git_seriate(
        &path,
        &[
            "settle",
            "--into",
            "main",
            "--no-cutoff",
            "--dry-run",
            "--stats",
        ],
    );
    assert!(ok, "{err}");
    assert_eq!(ours, (out, err));

    let mut set = SetOptions::default();
    set.statements = vec![("s0".into(), "other".into()), ("s1".into(), "other".into())];
    set.origin = Origin::Named;
    set.dry_run = true;
    let outcome = commands::lineage_set(&repo, &kit, &set).unwrap();
    let ours = rendered(|o, _| render::lineage_set(&outcome, o).unwrap());
    let (ok, out, err) = git_seriate(&path, &["lineage", "set", "--dry-run", "other", "s0", "s1"]);
    assert!(ok, "{err}");
    assert_eq!(ours, (out, err));

    let rows = commands::lineage_list(&repo, &kit, &ListOptions::default()).unwrap();
    let ours = rendered(|o, _| render::lineage_list(&rows, o).unwrap());
    let (ok, out, err) = git_seriate(&path, &["lineage", "list"]);
    assert!(ok, "{err}");
    assert_eq!(ours, (out, err));

    let mut roots = RootsOptions::default();
    roots.into = Some("main".into());
    roots.out = tmp.path().join("ours");
    let outcome = commands::roots(&repo, &kit, &roots).unwrap();
    let ours = rendered(|o, e| render::roots(&outcome, o, e).unwrap());
    let theirs = tmp.path().join("theirs");
    let (ok, out, err) = git_seriate(
        &path,
        &[
            "roots",
            "--into",
            "main",
            "--out-dir",
            theirs.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    assert!(ours.1.contains("lineage other left out"), "{ours:?}");
    let ours_dir = roots.out.to_str().unwrap();
    assert_eq!(
        (ours.0.replace(ours_dir, theirs.to_str().unwrap()), ours.1),
        (out, err)
    );
}

/// Test plan 5: the refusals moved into the functions.
#[test]
fn refusals_moved_into_the_functions() {
    let tmp = tempfile::tempdir().unwrap();
    let path = repo(tmp.path());
    let repo = gix::open(&path).unwrap();
    let kit = Kit::generic();
    let refused = |r: Result<commands::SettleOutcome, Error>| match r {
        Err(Error::Refused(m)) => m,
        other => panic!("{other:?}"),
    };

    let mut o = SettleOptions::default();
    o.into = Some("main".into());
    o.dry_run = true;
    o.research.highs_limit = Some(Duration::ZERO);
    let m = refused(commands::settle(&repo, &kit, &o));
    assert!(
        m.contains("--highs-limit 0: a positive number of seconds"),
        "{m}"
    );

    let mut o = SettleOptions::default();
    o.dry_run = true;
    o.research.highs_sources = Some(seriation::Sources {
        containment: false,
        deps: true,
        pins: false,
    });
    let m = refused(commands::settle(&repo, &kit, &o));
    assert!(
        m.contains("this front end reads no build info or pins"),
        "{m}"
    );

    let mut o = SettleOptions::default();
    o.dry_run = true;
    o.research.start = Some(Start {
        identities: vec!["s0".into(), "s1".into(), "s0".into()],
        sha256: String::new(),
    });
    let m = refused(commands::settle(&repo, &kit, &o));
    assert_eq!(m, "the starting order: s0 is named twice");

    let mut o = RootsOptions::default();
    o.into = Some("main".into());
    o.out = PathBuf::from("relative/out");
    match commands::roots(&repo, &kit, &o) {
        Err(Error::Refused(m)) => assert!(m.contains("a relative path"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert!(!Path::new("relative").exists());
}

/// Test plan 6: the record's message names the origin, from a fixed set.
#[test]
fn origins_name_the_record_s_message() {
    let tmp = tempfile::tempdir().unwrap();
    let path = repo(tmp.path());
    std::env::set_var("GIT_COMMITTER_NAME", "Settler");
    std::env::set_var("GIT_COMMITTER_EMAIL", "settler@example.com");
    let repo = gix::open(&path).unwrap();
    let kit = Kit::generic();
    let message = || {
        git(
            &path,
            &["log", "-1", "--format=%B", "refs/seriate/lineages"],
        )
    };

    let mut o = SetOptions::default();
    o.statements = vec![("s0".into(), "bundler".into())];
    o.origin = Origin::Stdin;
    commands::lineage_set(&repo, &kit, &o).unwrap();
    assert!(message().contains("set --from -"), "{}", message());

    let mut o = SetOptions::default();
    o.statements = vec![("pkg/s2".into(), "bundler".into())];
    assert_eq!(o.origin, Origin::Caller, "the default");
    commands::lineage_set(&repo, &kit, &o).unwrap();
    assert!(message().contains("set by a front end"), "{}", message());

    // `unset` states `default` only; `Named` one lineage only.
    let mut o = SetOptions::default();
    o.statements = vec![("s0".into(), "bundler".into())];
    o.origin = Origin::Unset;
    assert!(matches!(
        commands::lineage_set(&repo, &kit, &o),
        Err(Error::Refused(_))
    ));
    let mut o = SetOptions::default();
    o.statements = vec![("s0".into(), "a".into()), ("s1".into(), "b".into())];
    o.origin = Origin::Named;
    assert!(matches!(
        commands::lineage_set(&repo, &kit, &o),
        Err(Error::Refused(_))
    ));
}

/// Test plan 7: a repository of the former layout, refused by each
/// function.
#[test]
fn the_former_layout_is_refused_by_each_function() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("r.git");
    gix::init_bare(&path).unwrap();
    let dir = tmp.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    let (ok, _, err) = git_seriate(
        &path,
        &[
            "add",
            "--id",
            "s0",
            "--build-time",
            "1",
            dir.to_str().unwrap(),
        ],
    );
    assert!(ok, "{err}");
    let commit = git(&path, &["rev-parse", "refs/seriate/snapshots/s0"]);
    git(&path, &["update-ref", "refs/heads/s0", &commit]);
    git(&path, &["update-ref", "-d", "refs/seriate/snapshots/s0"]);

    let repo = gix::open(&path).unwrap();
    let kit = Kit::generic();
    let former = |r: Result<(), Error>| match r {
        Err(Error::Refused(m)) => assert!(m.contains("are still branches"), "{m}"),
        other => panic!("{other:?}"),
    };
    let mut roots = RootsOptions::default();
    roots.out = tmp.path().join("out");
    former(commands::settle(&repo, &kit, &SettleOptions::default()).map(drop));
    former(commands::lineage_list(&repo, &kit, &ListOptions::default()).map(drop));
    former(commands::lineage_set(&repo, &kit, &SetOptions::default()).map(drop));
    former(commands::roots(&repo, &kit, &roots).map(drop));
}
