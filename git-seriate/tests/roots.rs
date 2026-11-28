// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The combined tip, in an order the user gives (spec 0504): `--lineage`,
//! the lineages left out, and `roots`.

use std::path::{Path, PathBuf};
use std::process::Command;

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

/// A history `main` of two lineages: `default` (s0, s2) and `bundler` (s1),
/// each holding `a.txt` with its own content; `default` also `b.txt`.
fn history(root: &Path) -> PathBuf {
    let repo = root.join("r.git");
    gix::init_bare(&repo).unwrap();
    for (n, id) in ["s0", "s1", "s2"].iter().enumerate() {
        let dir = root.join(format!("d{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), format!("{id}\n")).unwrap();
        if *id != "s1" {
            std::fs::write(dir.join("b.txt"), "b\n").unwrap();
        }
        let time = (1_700_000_000 + n).to_string();
        let (ok, _, err) = git_seriate(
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
        assert!(ok, "{err}");
    }
    for args in [
        &["lineage", "set", "bundler", "s1"][..],
        &["settle", "--into", "main"][..],
    ] {
        let (ok, _, err) = git_seriate(&repo, args);
        assert!(ok, "{args:?}: {err}");
    }
    repo
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// Test 1: an unknown lineage, and one named twice, refused, naming the
/// history's lineages.
#[test]
fn the_order_is_checked() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = history(tmp.path());
    let out = tmp.path().join("roots");
    let out = out.to_str().unwrap();
    let (ok, _, err) = git_seriate(
        &repo,
        &["roots", "--into", "main", "--lineage", "nope", "--out", out],
    );
    assert!(!ok);
    assert!(
        err.contains("no lineage \"nope\"; its lineages: bundler, default"),
        "{err}"
    );
    let (ok, _, err) = git_seriate(
        &repo,
        &[
            "roots",
            "--into",
            "main",
            "--lineage",
            "default",
            "--lineage",
            "default",
            "--out",
            out,
        ],
    );
    assert!(!ok);
    assert!(err.contains("--lineage default given twice"), "{err}");
}

/// Test 2: no order, `default` alone; the other lineage said left out, with
/// its count of items.
#[test]
fn default_alone_without_an_order() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = history(tmp.path());
    let out = tmp.path().join("roots");
    let (ok, stdout, stderr) = git_seriate(
        &repo,
        &["roots", "--into", "main", "--out", out.to_str().unwrap()],
    );
    assert!(ok, "{stderr}");
    assert_eq!(stdout, format!("-I {}\n", out.join("default").display()));
    assert_eq!(
        stderr,
        "lineage bundler left out: 1 files (name it with --lineage)\n"
    );
    assert_eq!(read(out.join("default/a.txt")), "s2\n");
    assert!(!out.join("bundler").exists());
}

/// Test 3: two lineages holding one path, each its own content: both laid
/// out, the roots printed in the order given, the first's file the
/// combined tip's; nothing left out.
#[test]
fn roots_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = history(tmp.path());
    let out = tmp.path().join("roots");
    let (ok, stdout, stderr) = git_seriate(
        &repo,
        &[
            "roots",
            "--into",
            "main",
            "--lineage",
            "bundler",
            "--lineage",
            "default",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(ok, "{stderr}");
    assert_eq!(stderr, "", "nothing left out");
    assert_eq!(
        stdout,
        format!(
            "-I {}\n-I {}\n",
            out.join("bundler").display(),
            out.join("default").display()
        )
    );
    assert_eq!(read(out.join("bundler/a.txt")), "s1\n");
    assert_eq!(read(out.join("default/a.txt")), "s2\n");
    assert!(
        !out.join("bundler/b.txt").exists(),
        "each root its lineage's own items"
    );

    // The combined tip, as a library reads it: a.txt from bundler, b.txt,
    // which only default holds, from default.
    let r = gix::open(&repo).unwrap();
    let history = git_seriate::history::read_history(&r, "main").unwrap();
    let items = git_seriate::plugins::Pattern(None);
    let order =
        git_seriate::combine::order(&r, &history, &["bundler".into(), "default".into()], &items)
            .unwrap();
    let combined = git_seriate::combine::combined(&r, &history, &order, &items).unwrap();
    let lineage_of: Vec<(&str, &str)> = combined
        .iter()
        .map(|(path, (lineage, _))| (path.as_str(), lineage.as_str()))
        .collect();
    assert_eq!(lineage_of, [("a.txt", "bundler"), ("b.txt", "default")]);
}

/// Test 4: `--out` naming a directory that holds files: refused, nothing
/// written.
#[test]
fn roots_refuses_a_used_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = history(tmp.path());
    let out = tmp.path().join("roots");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("left.txt"), "from before\n").unwrap();
    let (ok, _, err) = git_seriate(
        &repo,
        &["roots", "--into", "main", "--out", out.to_str().unwrap()],
    );
    assert!(!ok);
    assert!(
        err.contains("not empty; give a new or empty directory"),
        "{err}"
    );
    assert!(!out.join("default").exists());
}
