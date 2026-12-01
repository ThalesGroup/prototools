// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The element-wise comparator (spec 0512 test plan): one test per case of
//! its definition (S1), on descriptors written by hand and stored as the
//! history stores them; then the command line.

use std::path::{Path, PathBuf};
use std::process::Command;

use git_seriate_fdp::elements::ByElements;
use git_seriate_fdp::extract::{extract_files, Options as ExtractOptions};
use git_seriate_fdp::kit;
use prototext_upb::text_format::parse_descriptor;
use seriation::{Comparator, Containment};

use Containment::{FirstInSecond, Incomparable, SecondInFirst};

/// Descriptors in text format, stored as the history stores them: the
/// kit's renderer's form, which the comparator reads.
struct Store {
    _dir: tempfile::TempDir,
    kit: git_seriate::cli::Kit,
}

impl Store {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let r = gix::init_bare(dir.path().join("repo.git")).unwrap();
        let kit = kit(&r).unwrap();
        Store { _dir: dir, kit }
    }

    fn stored(&self, text: &str) -> Vec<u8> {
        let wire = parse_descriptor(text, false).unwrap();
        self.kit.renderer.render("f.pb", &wire).unwrap()
    }

    fn compare(&self, a: &str, b: &str) -> Containment {
        ByElements::new().compare(&self.stored(a), &self.stored(b))
    }
}

const BASE: &str = r#"name: "f.proto" package: "p"
  message_type { name: "M"
    field { name: "a" number: 1 type: TYPE_INT32 label: LABEL_OPTIONAL json_name: "a" } }
  enum_type { name: "E" value { name: "E0" number: 0 } }
  service { name: "S" method { name: "Do" input_type: ".p.M" output_type: ".p.M" } }"#;

/// `BASE` with `extra` added inside the descriptor's top level.
fn with(extra: &str) -> String {
    format!("{BASE}\n{extra}")
}

#[test]
fn an_addition_directs_the_pair_both_ways() {
    let s = Store::new();
    let added = [
        // A message.
        with(r#"message_type { name: "N" }"#),
        // An enum value.
        BASE.replace(r#"number: 0 } }"#, r#"number: 0 } value { name: "E1" number: 1 } }"#),
        // A field.
        BASE.replace(
            r#"json_name: "a" } }"#,
            r#"json_name: "a" } field { name: "b" number: 2 type: TYPE_STRING label: LABEL_OPTIONAL } }"#,
        ),
        // A service, and a method.
        with(r#"service { name: "T" }"#),
        BASE.replace(
            r#"output_type: ".p.M" } }"#,
            r#"output_type: ".p.M" } method { name: "Undo" input_type: ".p.M" output_type: ".p.M" } }"#,
        ),
    ];
    for b in &added {
        assert_eq!(s.compare(BASE, b), FirstInSecond, "{b}");
        assert_eq!(s.compare(b, BASE), SecondInFirst, "a removal: {b}");
    }
}

#[test]
fn an_addition_and_a_removal_leave_it_undirected() {
    let s = Store::new();
    let a = with(r#"message_type { name: "N" }"#);
    let b = with(r#"message_type { name: "O" }"#);
    assert_eq!(s.compare(&a, &b), Incomparable);
}

#[test]
fn a_fields_identity_is_all_its_parts() {
    let s = Store::new();
    let field =
        r#"field { name: "a" number: 1 type: TYPE_INT32 label: LABEL_OPTIONAL json_name: "a" }"#;
    for changed in [
        r#"field { name: "z" number: 1 type: TYPE_INT32 label: LABEL_OPTIONAL json_name: "z" }"#,
        r#"field { name: "a" number: 9 type: TYPE_INT32 label: LABEL_OPTIONAL json_name: "a" }"#,
        r#"field { name: "a" number: 1 type: TYPE_INT64 label: LABEL_OPTIONAL json_name: "a" }"#,
        r#"field { name: "a" number: 1 type: TYPE_INT32 label: LABEL_REPEATED json_name: "a" }"#,
    ] {
        let b = BASE.replace(field, changed);
        assert_ne!(b, BASE);
        assert_eq!(s.compare(BASE, &b), Incomparable, "{changed}");
    }
}

#[test]
fn what_is_ignored_leaves_equal_sets_undirected() {
    let s = Store::new();
    let changes = [
        // An option, and json_name.
        BASE.replace(
            r#"json_name: "a" }"#,
            r#"json_name: "a" options { deprecated: true } }"#,
        ),
        BASE.replace(r#"json_name: "a""#, r#"json_name: "A""#),
        // An extension, top-level.
        with(
            r#"extension { name: "x" number: 100 type: TYPE_INT32 label: LABEL_OPTIONAL extendee: ".p.M" }"#,
        ),
        // A oneof, and the field's membership.
        BASE.replace(
            r#"label: LABEL_OPTIONAL json_name: "a" } }"#,
            r#"label: LABEL_OPTIONAL json_name: "a" oneof_index: 0 } oneof_decl { name: "o" } }"#,
        ),
        // Reserved names.
        BASE.replace(
            r#"json_name: "a" } }"#,
            r#"json_name: "a" } reserved_name: "old" }"#,
        ),
        // A streaming flag.
        BASE.replace(
            r#"output_type: ".p.M" }"#,
            r#"output_type: ".p.M" client_streaming: true }"#,
        ),
        // The syntax, an import, a file option.
        with(r#"syntax: "proto3" dependency: "other.proto" options { go_package: "x/y" }"#),
    ];
    for b in &changes {
        assert_ne!(b.as_str(), BASE, "the change applies");
        assert_eq!(s.compare(BASE, b), Incomparable, "{b}");
    }
}

#[test]
fn nested_messages_enums_and_map_entries_are_walked() {
    let s = Store::new();
    let nested = with(
        r#"message_type { name: "Outer"
             nested_type { name: "Inner" field { name: "i" number: 1 type: TYPE_INT32 label: LABEL_OPTIONAL } }
             enum_type { name: "Kind" value { name: "K0" number: 0 } }
             nested_type { name: "TagsEntry" options { map_entry: true }
               field { name: "key" number: 1 type: TYPE_STRING label: LABEL_OPTIONAL }
               field { name: "value" number: 2 type: TYPE_STRING label: LABEL_OPTIONAL } } }"#,
    );
    let deeper = [
        nested.replace(
            r#"field { name: "i" number: 1 type: TYPE_INT32 label: LABEL_OPTIONAL } }"#,
            r#"field { name: "i" number: 1 type: TYPE_INT32 label: LABEL_OPTIONAL } field { name: "j" number: 2 type: TYPE_INT32 label: LABEL_OPTIONAL } }"#,
        ),
        nested.replace(
            r#"value { name: "K0" number: 0 } }"#,
            r#"value { name: "K0" number: 0 } value { name: "K1" number: 1 } }"#,
        ),
        nested.replace(
            r#"field { name: "value" number: 2 type: TYPE_STRING label: LABEL_OPTIONAL } }"#,
            r#"field { name: "value" number: 2 type: TYPE_STRING label: LABEL_OPTIONAL } field { name: "extra" number: 3 type: TYPE_STRING label: LABEL_OPTIONAL } }"#,
        ),
    ];
    for b in &deeper {
        assert_ne!(*b, nested);
        assert_eq!(s.compare(&nested, b), FirstInSecond, "{b}");
    }
}

#[test]
fn the_comparator_is_symmetric() {
    let s = Store::new();
    let versions: Vec<Vec<u8>> = [
        BASE.to_string(),
        with(r#"message_type { name: "N" }"#),
        with(r#"message_type { name: "O" }"#),
        with(r#"message_type { name: "N" } message_type { name: "O" }"#),
        BASE.replace(r#"json_name: "a""#, r#"json_name: "A""#),
    ]
    .iter()
    .map(|t| s.stored(t))
    .collect();
    let c = ByElements::new();
    let mirror = |x: Containment| match x {
        FirstInSecond => SecondInFirst,
        SecondInFirst => FirstInSecond,
        other => other,
    };
    for a in &versions {
        for b in &versions {
            assert_eq!(c.compare(a, b), mirror(c.compare(b, a)));
            assert_ne!(c.compare(a, b), Containment::Equal, "never Equal");
        }
    }
}

#[test]
fn an_unreadable_version_is_incomparable_and_counted() {
    let s = Store::new();
    let c = ByElements::new();
    let good = s.stored(BASE);
    let bad = b"not a descriptor {{{".to_vec();
    assert_eq!(c.compare(&good, &bad), Incomparable);
    assert_eq!(c.compare(&bad, &good), Incomparable);
    assert_eq!(c.unreadable(), 1, "one version, read once");
}

#[test]
fn each_version_is_read_once_per_file() {
    let s = Store::new();
    let c = ByElements::new();
    let v: Vec<Vec<u8>> = [
        BASE.to_string(),
        with(r#"message_type { name: "N" }"#),
        with(r#"message_type { name: "N" } message_type { name: "O" }"#),
    ]
    .iter()
    .map(|t| s.stored(t))
    .collect();
    for a in &v {
        for b in &v {
            c.compare(a, b);
        }
    }
    assert_eq!(c.reads(), 3);
    c.end_file();
    c.compare(&v[0], &v[1]);
    assert_eq!(c.reads(), 5, "read again after the file is done");
}

// ── The command line ──────────────────────────────────────────────────────

fn git_seriate_fdp(repo: &Path, args: &[&str]) -> (bool, String, String) {
    let home = repo.parent().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_git-seriate-fdp"))
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("SSH_AUTH_SOCK")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// An executable holding `fdp`, between zeros.
fn executable(dir: &Path, name: &str, fdp: &[u8]) -> PathBuf {
    let mut bytes = vec![0u8; 64];
    bytes.extend_from_slice(fdp);
    bytes.extend_from_slice(&[0u8; 64]);
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A store of three snapshots, each adding a message to the last.
fn three_snapshots(tmp: &Path) -> PathBuf {
    let path = tmp.join("repo.git");
    let r = gix::init_bare(&path).unwrap();
    let kit = kit(&r).unwrap();
    for (i, text) in [
        BASE.to_string(),
        with(r#"message_type { name: "N" }"#),
        with(r#"message_type { name: "N" } message_type { name: "O" }"#),
    ]
    .iter()
    .enumerate()
    {
        let fdp = parse_descriptor(text, false).unwrap();
        let file = executable(tmp, &format!("x{i}"), &fdp);
        let mut warnings = Vec::new();
        extract_files(
            &r,
            &kit,
            &[file],
            &ExtractOptions {
                id: Some(format!("x{i}")),
                build_time: Some(1_700_000_000 + i as i64 * 86_400),
                ..ExtractOptions::default()
            },
            &mut warnings,
        )
        .unwrap();
    }
    path
}

/// The history's record's message.
fn record(path: &Path) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(["log", "-1", "--format=%B", "refs/seriate/histories/main"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Spec 0513: the element comparator unless told otherwise; the text one
/// still selectable, and its record without a comparator line.
#[test]
fn the_fdp_default_is_elements_and_text_is_selectable() {
    let tmp = tempfile::tempdir().unwrap();
    let path = three_snapshots(tmp.path());
    let (ok, _, err) =
        git_seriate_fdp(&path, &["settle", "--into", "main", "--dry-run", "--stats"]);
    assert!(ok, "{err}");
    let (ok, _, err) = git_seriate_fdp(&path, &["settle", "--into", "main"]);
    assert!(ok, "{err}");
    assert!(record(&path).contains("sort comparator: elements\n"));

    let tmp = tempfile::tempdir().unwrap();
    let path = three_snapshots(tmp.path());
    let (ok, _, err) =
        git_seriate_fdp(&path, &["settle", "--into", "main", "--comparator", "text"]);
    assert!(ok, "{err}");
    assert!(
        !record(&path).contains("sort comparator"),
        "{}",
        record(&path)
    );
}

#[test]
fn settle_comparator_and_window() {
    let tmp = tempfile::tempdir().unwrap();
    let path = three_snapshots(tmp.path());

    // An unknown comparator: refused, naming the ones there are.
    let (ok, _, err) =
        git_seriate_fdp(&path, &["settle", "--into", "main", "--comparator", "nope"]);
    assert!(!ok);
    assert!(err.contains("there are: elements, text"), "{err}");
    let (ok, _, err) = git_seriate_fdp(&path, &["settle", "--into", "main", "--window", "0"]);
    assert!(!ok);
    assert!(err.contains("--window 0"), "{err}");

    // The element comparator, no window: the history's record says so.
    let (ok, _, err) = git_seriate_fdp(
        &path,
        &[
            "settle",
            "--into",
            "main",
            "--comparator",
            "elements",
            "--window",
            "none",
            "--stats",
        ],
    );
    assert!(ok, "{err}");
    assert!(
        err.contains("3 comparison(s), 3 ordered"),
        "every pair directed: {err}"
    );
    let message = record(&path);
    assert!(message.contains("sort comparator: elements\n"), "{message}");
    assert!(message.contains("sort window: none\n"), "{message}");
    assert!(!message.contains("sort phases"), "{message}");

    // Score takes the same options.
    let (ok, out, err) = git_seriate_fdp(
        &path,
        &["score", "--into", "main", "--comparator", "elements"],
    );
    assert!(ok, "{err}");
    assert!(out.contains("signals=3"), "{out}");
}
