// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Invariant 0006 (spec 0555 S13): a dry run writes nothing. Each command
//! with `--dry-run` runs on a store built here, and the store's directory
//! is the same, byte for byte, after all of them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use git_seriate::format::Source;
use git_seriate::store::{self, Item, NewSnapshot};

fn varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn len_field(number: u64, payload: &[u8], out: &mut Vec<u8>) {
    varint(number << 3 | 2, out);
    varint(payload.len() as u64, out);
    out.extend_from_slice(payload);
}

/// A `FileDescriptorProto`: `name`, and a message type per name.
fn file(name: &str, types: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    len_field(1, name.as_bytes(), &mut out);
    for t in types {
        let mut m = Vec::new();
        len_field(1, t.as_bytes(), &mut m);
        len_field(4, &m, &mut out);
    }
    out
}

/// Three snapshots of one file, two settled into `main`, the third not
/// yet; s1 stated in lineage `other`.
fn store(root: &Path) -> PathBuf {
    let path = root.join("store.git");
    gix::init_bare(&path).unwrap();
    let config = path.join("config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[user]\n\tname = Settler\n\temail = settler@example.com\n");
    std::fs::write(&config, text).unwrap();
    let repo = gix::open(&path).unwrap();
    let kit = git_seriate_fdp::kit(&repo).unwrap();
    let snapshot = |id: &str, n: i64, types: &[&str]| NewSnapshot {
        source: Source {
            identity: id.into(),
            build_time: 1_700_000_000 + n * 86_400,
            order_hint: None,
            group: None,
            metadata: Vec::new(),
        },
        items: vec![Item {
            path: "a.pb".into(),
            bytes: file("a.proto", types),
            record: Vec::new(),
            origin: None,
            registrant: None,
        }],
        rejected: Vec::new(),
        record: Vec::new(),
        builds: Default::default(),
    };
    store::add(&repo, snapshot("s0", 0, &["A"])).unwrap();
    store::add(&repo, snapshot("s1", 1, &["A", "B"])).unwrap();
    let mut settle = git_seriate::commands::SettleOptions::default();
    settle.into = Some("main".into());
    git_seriate::commands::settle(&repo, &kit, &settle).unwrap();
    let mut set = git_seriate::commands::SetOptions::default();
    set.statements = vec![("s1".into(), "other".into())];
    git_seriate::commands::lineage_set(&repo, &kit, &set).unwrap();
    store::add(&repo, snapshot("s2", 2, &["A", "B", "C"])).unwrap();
    path
}

/// Every file under `dir`, by relative path, with its bytes.
fn digest(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(
                    p.strip_prefix(dir).unwrap().to_path_buf(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    out
}

/// Each command with `--dry-run` on the store at `path`, the store
/// compared after each with what it was before.
fn dry_runs_leave(path: &Path, home: &Path) {
    let before = digest(path);
    for args in [
        &["settle", "--dry-run", "--into", "main"][..],
        &["settle", "--dry-run", "--into", "main", "--verify-canon"],
        &[
            "forget",
            "--dry-run",
            "--into",
            "main",
            "--reason",
            "x",
            "s0",
        ],
        &["prune", "--dry-run", "--glob", "s2"],
        &["prune", "--dry-run", "--all"],
        &[
            "compact",
            "--dry-run",
            "--into",
            "main",
            "--cutoff",
            "2030-01-01",
        ],
        &["lineage", "set", "--dry-run", "other", "s2"],
        &["lineage", "unset", "--dry-run", "s1"],
        &["migrate", "--dry-run"],
    ] {
        let out = git_seriate_fdp(path, home, args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(digest(path), before, "{args:?} wrote");
    }
}

/// The binary in `path`, with no agent, no askpass, no system or user
/// configuration.
fn git_seriate_fdp(path: &Path, home: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_git-seriate-fdp"))
        .arg("-C")
        .arg(path)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("HOME", home)
        .env_remove("SSH_AUTH_SOCK")
        .env_remove("SSH_ASKPASS")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn a_dry_run_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let path = store(tmp.path());
    dry_runs_leave(&path, tmp.path());
}

/// Spec 0555 D5: a dry run signs nothing, so a store set to sign with a
/// key that can't be used previews all the same, and asks nothing.
#[test]
fn a_dry_run_signs_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let path = store(tmp.path());
    let config = path.join("config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    let key = tmp.path().join("no-such-key");
    text.push_str(&format!(
        "[commit]\n\tgpgSign = true\n[gpg]\n\tformat = ssh\n[user]\n\tsigningKey = {}\n",
        key.display()
    ));
    std::fs::write(&config, text).unwrap();
    dry_runs_leave(&path, tmp.path());
    // The same settle for real signs, and fails: the key is not there.
    let out = git_seriate_fdp(&path, tmp.path(), &["settle", "--into", "main"]);
    assert!(!out.status.success(), "a real settle signed with no key");
}
