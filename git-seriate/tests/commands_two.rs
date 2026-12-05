// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The commands as library functions, part two (spec 0537): outcomes
//! rendered give the binary's text; the destructive three need their
//! selection; a meeting's refusal as data, and the store after it; the
//! snapshot validator on every route; `snapshot_from_dir`. Outside the
//! crate: options built from `Default` and set by field (test plan 9).

use std::path::{Path, PathBuf};
use std::process::Command;

use git_seriate::cli::{snapshot_from_dir, FromDir, Kit};
use git_seriate::commands::{
    self, render, AddOptions, CompactOptions, ForgetOptions, ImportOptions, ListStoreOptions,
    Prune, PruneOptions, Refused, ScoreOptions,
};
use git_seriate::format::Source;
use git_seriate::store::{Item, NewSnapshot};
use git_seriate::Error;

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

fn ok(repo: &Path, args: &[&str]) -> (String, String) {
    let (ok, out, err) = git_seriate(repo, args);
    assert!(ok, "{args:?}: {err}");
    (out, err)
}

fn env() {
    std::env::set_var("GIT_COMMITTER_NAME", "Settler");
    std::env::set_var("GIT_COMMITTER_EMAIL", "settler@example.com");
}

fn dir_with(root: &Path, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = root.join(name);
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

/// A repository with snapshots s0, s1, s2 settled into `main`.
fn repo(root: &Path, name: &str) -> PathBuf {
    let repo = root.join(name);
    gix::init_bare(&repo).unwrap();
    for n in 0..3 {
        let dir = dir_with(
            root,
            &format!("{name}-d{n}"),
            &[("a.txt", &format!("{n}\n"))],
        );
        let id = format!("s{n}");
        let time = (1_700_000_000 + n * 86_400).to_string();
        ok(
            &repo,
            &[
                "add",
                "--id",
                &id,
                "--build-time",
                &time,
                dir.to_str().unwrap(),
            ],
        );
    }
    ok(&repo, &["settle", "--into", "main"]);
    repo
}

/// A copy of a repository, for a destructive call beside the binary's.
fn copy(from: &Path, to: &Path) -> PathBuf {
    let out = Command::new("cp")
        .arg("-r")
        .arg(from)
        .arg(to)
        .output()
        .unwrap();
    assert!(out.status.success());
    to.to_path_buf()
}

/// The identities of `prune`'s rows.
fn names(rows: &[commands::PrunedRow]) -> Vec<&str> {
    rows.iter().map(|r| r.identity.as_str()).collect()
}

fn rendered(f: impl FnOnce(&mut Vec<u8>, &mut Vec<u8>)) -> (String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    f(&mut out, &mut err);
    (
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn snapshot(identity: &str, files: &[(&str, &str)]) -> NewSnapshot {
    NewSnapshot {
        source: Source {
            identity: identity.into(),
            build_time: 1_700_900_000,
            order_hint: None,
            group: None,
            metadata: Vec::new(),
        },
        items: files
            .iter()
            .map(|(p, t)| Item {
                path: (*p).into(),
                bytes: t.as_bytes().to_vec(),
                record: Vec::new(),
                origin: None,
                registrant: None,
            })
            .collect(),
        rejected: Vec::new(),
        record: Vec::new(),
        builds: Default::default(),
    }
}

/// Test plan 3: each function's outcome, rendered, equals the binary's
/// text; a destructive call on a copy beside the binary's on the original.
#[test]
fn renderers_give_the_binary_s_text() {
    env();
    let tmp = tempfile::tempdir().unwrap();
    let path = repo(tmp.path(), "r.git");
    let r = gix::open(&path).unwrap();
    let kit = Kit::generic();

    let mut o = ScoreOptions::default();
    o.into = Some("main".into());
    let ours =
        rendered(|a, b| render::score(&commands::score(&r, &kit, &o).unwrap(), a, b).unwrap());
    assert_eq!(ours, ok(&path, &["score", "--into", "main"]));
    let mut o = ScoreOptions::default();
    o.order = vec!["s2".into(), "s0".into(), "s1".into()];
    let ours =
        rendered(|a, b| render::score(&commands::score(&r, &kit, &o).unwrap(), a, b).unwrap());
    assert_eq!(ours, ok(&path, &["score", "s2", "s0", "s1"]));

    for record_only in [false, true] {
        let mut o = ListStoreOptions::default();
        o.record_only = record_only;
        let ours =
            rendered(|a, _| render::list(&commands::list(&r, &kit, &o).unwrap(), a).unwrap());
        let args: &[&str] = if record_only {
            &["list", "--record-only"]
        } else {
            &["list"]
        };
        assert_eq!(ours, ok(&path, args));
    }

    let mut o = ForgetOptions::default();
    o.into = Some("main".into());
    o.dry_run = true;
    let outcome = commands::forget(&r, &kit, &["s1".into()], "test", &o).unwrap();
    let ours = rendered(|a, b| render::forget(&outcome, a, b).unwrap());
    assert_eq!(
        ours,
        ok(
            &path,
            &[
                "forget",
                "--into",
                "main",
                "--reason",
                "test",
                "--dry-run",
                "s1"
            ]
        )
    );

    let mut o = CompactOptions::default();
    o.into = Some("main".into());
    o.dry_run = true;
    let outcome = commands::compact(&r, &kit, 1_700_100_000, &o).unwrap();
    let ours = rendered(|a, b| render::compact(&outcome, a, b).unwrap());
    assert_eq!(
        ours,
        ok(
            &path,
            &[
                "compact",
                "--into",
                "main",
                "--cutoff",
                "1700100000",
                "--dry-run"
            ]
        )
    );

    // Destructive: the function on a copy, the binary on the original.
    let other = copy(&path, &tmp.path().join("copy.git"));
    let o2 = gix::open(&other).unwrap();
    let outcome = commands::prune(
        &o2,
        &kit,
        Prune::Glob("s1".into()),
        &PruneOptions::default(),
    )
    .unwrap();
    let ours = rendered(|a, _| render::prune(&outcome, a).unwrap());
    assert_eq!(ours, ok(&path, &["prune", "--glob", "s1"]));
    let outcome = commands::prune(&o2, &kit, Prune::All, &PruneOptions::default()).unwrap();
    let ours = rendered(|a, _| render::prune(&outcome, a).unwrap());
    assert_eq!(ours, ok(&path, &["prune", "--all"]));

    // add, to the store and to an archive.
    let dir = dir_with(tmp.path(), "new", &[("b.txt", "b\n")]);
    let theirs = ok(
        &path,
        &[
            "add",
            "--id",
            "n1",
            "--build-time",
            "1700950000",
            dir.to_str().unwrap(),
        ],
    );
    let mut from = FromDir::default();
    from.id = Some("n1".into());
    from.build_time = Some(1_700_950_000);
    let outcome = commands::add(
        &o2,
        &kit,
        snapshot_from_dir(&dir, &from).unwrap(),
        &AddOptions::default(),
    )
    .unwrap();
    let shown = dir.display().to_string();
    let ours = rendered(|a, b| render::add(&outcome, &shown, a, b).unwrap());
    assert_eq!(ours, theirs);
    let tar = tmp.path().join("n1.tar");
    let theirs = ok(
        &path,
        &[
            "add",
            "--id",
            "n1",
            "--build-time",
            "1700950000",
            "--tar-out",
            tar.to_str().unwrap(),
            dir.to_str().unwrap(),
        ],
    );
    let (added, _) = commands::add_to_archive(snapshot_from_dir(&dir, &from).unwrap()).unwrap();
    let ours = rendered(|a, b| render::added(&added, &shown, a, b).unwrap());
    assert_eq!(ours, theirs);

    // import, an absolute path given to the function.
    let source = repo(tmp.path(), "src.git");
    let theirs = ok(&path, &["import", source.to_str().unwrap()]);
    let outcome = commands::import(
        &o2,
        &kit,
        std::slice::from_ref(&source),
        &ImportOptions::default(),
    )
    .unwrap();
    let ours = rendered(|a, b| render::import(&outcome, a, b).unwrap());
    assert_eq!(ours, theirs);
}

/// Test plan 4: `forget` with no identity refused; `Prune::Glob` deletes
/// only what matches, `Prune::All` what `prune` with no glob deletes.
#[test]
fn the_destructive_three_need_their_selection() {
    env();
    let tmp = tempfile::tempdir().unwrap();
    let path = repo(tmp.path(), "r.git");
    let r = gix::open(&path).unwrap();
    let kit = Kit::generic();
    assert!(matches!(
        commands::forget(&r, &kit, &[], "why", &ForgetOptions::default()),
        Err(Error::Refused(_))
    ));
    let listed = || {
        commands::list(&r, &kit, &ListStoreOptions::default())
            .unwrap()
            .into_iter()
            .map(|row| row.identity)
            .collect::<Vec<_>>()
    };
    let o = commands::prune(&r, &kit, Prune::Glob("s1".into()), &PruneOptions::default()).unwrap();
    assert_eq!(names(&o.deleted), ["s1"]);
    assert_eq!(listed(), ["s0", "s2"]);
    let o = commands::prune(&r, &kit, Prune::All, &PruneOptions::default()).unwrap();
    assert_eq!(names(&o.deleted), ["s0", "s2"]);
    assert!(listed().is_empty());
}

/// Test plan 5: a meeting's refusal as data; the store after it; `import`
/// refused at the second of three, then called again.
#[test]
fn a_meeting_s_refusal_and_the_store_after_it() {
    env();
    let tmp = tempfile::tempdir().unwrap();
    let path = repo(tmp.path(), "r.git");
    let r = gix::open(&path).unwrap();
    let kit = Kit::generic();
    // s1's history holds another snapshot: refused, nothing written.
    let before = std::process::Command::new("git")
        .args(["-C", path.to_str().unwrap(), "for-each-ref"])
        .output()
        .unwrap()
        .stdout;
    let refusal = commands::add(
        &r,
        &kit,
        snapshot("s1", &[("a.txt", "other\n")]),
        &AddOptions::default(),
    );
    let Err(Error::MeetingRefused(refused)) = refusal else {
        panic!("not refused: {refusal:?}")
    };
    assert_eq!(refused.meeting().refused[0].identity, "s1");
    assert!(matches!(refused.as_ref(), Refused::Add(_)));
    let after = std::process::Command::new("git")
        .args(["-C", path.to_str().unwrap(), "for-each-ref"])
        .output()
        .unwrap()
        .stdout;
    assert_eq!(before, after, "the store and the history unchanged");

    // Three repositories: a new snapshot; another s1; a new one.
    let one = tmp.path().join("one.git");
    gix::init_bare(&one).unwrap();
    commands::add(
        &gix::open(&one).unwrap(),
        &kit,
        snapshot("x", &[("x.txt", "x\n")]),
        &AddOptions::default(),
    )
    .unwrap();
    let two = tmp.path().join("two.git");
    gix::init_bare(&two).unwrap();
    commands::add(
        &gix::open(&two).unwrap(),
        &kit,
        snapshot("s1", &[("a.txt", "other\n")]),
        &AddOptions::default(),
    )
    .unwrap();
    let three = tmp.path().join("three.git");
    gix::init_bare(&three).unwrap();
    commands::add(
        &gix::open(&three).unwrap(),
        &kit,
        snapshot("y", &[("y.txt", "y\n")]),
        &AddOptions::default(),
    )
    .unwrap();
    let from = [one.clone(), two.clone(), three.clone()];
    let refusal = commands::import(&r, &kit, &from, &ImportOptions::default());
    let Err(Error::MeetingRefused(refused)) = refusal else {
        panic!("not refused: {refusal:?}")
    };
    let Refused::Import(o) = refused.as_ref() else {
        panic!("not import's")
    };
    assert_eq!(o.imported.len(), 1);
    assert_eq!(o.imported[0].imported.copied, ["x"]);
    assert_eq!(o.not_attempted, std::slice::from_ref(&three));
    assert_eq!(refused.meeting().refused[0].identity, "s1");
    let ids: Vec<String> = commands::list(&r, &kit, &ListStoreOptions::default())
        .unwrap()
        .into_iter()
        .map(|row| row.identity)
        .collect();
    assert!(
        ids.contains(&"x".to_string()) && !ids.contains(&"y".to_string()),
        "{ids:?}"
    );

    // The history's s1 forgotten, called again: x already here.
    let mut f = ForgetOptions::default();
    f.into = Some("main".into());
    commands::forget(&r, &kit, &["s1".into()], "replaced", &f).unwrap();
    let o = commands::import(&r, &kit, &from, &ImportOptions::default()).unwrap();
    assert_eq!(o.imported[0].imported.present, ["x"]);
    assert!(o.imported[0].imported.copied.is_empty());

    // A relative path: refused.
    assert!(matches!(
        commands::import(
            &r,
            &kit,
            &[PathBuf::from("one.git")],
            &ImportOptions::default()
        ),
        Err(Error::Refused(_))
    ));
}

/// Test plan 6: the validator, on caller-built snapshots and on
/// `read_dir`'s.
#[test]
fn snapshots_are_checked_on_every_route() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("r.git");
    gix::init_bare(&path).unwrap();
    let r = gix::open(&path).unwrap();
    let kit = Kit::generic();
    for bad in ["/abs.txt", "a//b.txt", "./a.txt", "a/../b.txt"] {
        let s = snapshot("bad", &[(bad, "x\n")]);
        assert!(
            matches!(commands::check_snapshot(&s), Err(Error::Refused(_))),
            "{bad}"
        );
        assert!(commands::add_to_archive(s).is_err(), "{bad}");
    }
    let twice = snapshot("bad", &[("a.txt", "1\n"), ("a.txt", "2\n")]);
    assert!(commands::add(&r, &kit, twice, &AddOptions::default()).is_err());
    let malformed = snapshot("bad..id", &[("a.txt", "1\n")]);
    assert!(commands::add(&r, &kit, malformed, &AddOptions::default()).is_err());

    // read_dir: awkward names pass; an item under `.git` passes the
    // validator and is rejected by the store, with a warning, as before
    // 0537 (measured: `.git/HEAD: refused (invalid: The .git name may never
    // be used)`, the rest added).
    let awkward = dir_with(
        tmp.path(),
        "awkward",
        &[
            ("a b.txt", "1\n"),
            (".hidden", "2\n"),
            ("é/ü.txt", "3\n"),
            ("-dash", "4\n"),
            (".git/HEAD", "ref\n"),
        ],
    );
    let mut from = FromDir::default();
    from.id = Some("awkward".into());
    assert!(commands::check_snapshot(&snapshot_from_dir(&awkward, &from).unwrap()).is_ok());
    let (ok, out, err) = git_seriate(
        &path,
        &["add", "--id", "awkward", awkward.to_str().unwrap()],
    );
    assert!(ok, "{err}");
    assert!(out.contains("added awkward"), "{out}");
    assert!(err.contains(".git/HEAD: refused"), "{err}");
}

/// Test plan 7: `snapshot_from_dir` gives the snapshot `add DIR` stores.
#[test]
fn snapshot_from_dir_is_add_dir_s() {
    env();
    let tmp = tempfile::tempdir().unwrap();
    let dir = dir_with(tmp.path(), "d", &[("a.txt", "a\n"), ("sub/b.txt", "b\n")]);
    let builds = tmp.path().join("builds.yaml");
    std::fs::write(&builds, "bin/app: {path: example.com/app}\n").unwrap();
    let theirs = tmp.path().join("theirs.git");
    gix::init_bare(&theirs).unwrap();
    ok(
        &theirs,
        &[
            "add",
            "--id",
            "s",
            "--build-time",
            "1700000000",
            "--order-hint",
            "7",
            "--group",
            "g",
            "--meta",
            "k=v",
            "--builds",
            builds.to_str().unwrap(),
            dir.to_str().unwrap(),
        ],
    );
    let ours = tmp.path().join("ours.git");
    gix::init_bare(&ours).unwrap();
    let mut from = FromDir::default();
    from.id = Some("s".into());
    from.build_time = Some(1_700_000_000);
    from.order_hint = Some(7);
    from.group = Some("g".into());
    from.metadata = vec![("k".into(), "v".into())];
    from.builds = Some(builds);
    commands::add(
        &gix::open(&ours).unwrap(),
        &Kit::generic(),
        snapshot_from_dir(&dir, &from).unwrap(),
        &AddOptions::default(),
    )
    .unwrap();
    let tip = |repo: &Path| {
        String::from_utf8(
            Command::new("git")
                .args([
                    "-C",
                    repo.to_str().unwrap(),
                    "rev-parse",
                    "refs/seriate/snapshots/s",
                ])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
    };
    assert_eq!(tip(&ours), tip(&theirs));
}
