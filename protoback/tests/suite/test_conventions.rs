// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Spec 0553 in protoback: what a missing input exits, `-q` with a policy,
//! `instantiate` as a subcommand, `--db-out`, and the former spellings.

use crate::common::{fixture, protoback, protoback_command, tmp};
use std::path::PathBuf;

/// `a.textpb`, which imports `b.proto`, not given: a missing import.
fn inputs(test: &str) -> PathBuf {
    let d = tmp(test).join("in");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::copy(fixture("warning_codes/a.textpb"), d.join("a.textpb")).unwrap();
    d
}

/// Test 8: a missing import is W5, exit 0, and 3 under `--fail-on W5`; a
/// named input missing fails the run, exit 1, the others still written.
#[test]
fn a_missing_import_is_not_a_missing_input() {
    let inp = inputs("a_missing_import_is_not_a_missing_input");
    let out = inp.parent().unwrap().join("out");
    let base = |extra: &[&str], files: &[&str]| {
        let mut args = vec![
            format!("-I{}", inp.display()),
            "-O".into(),
            out.display().to_string(),
        ];
        args.extend(extra.iter().map(|a| a.to_string()));
        args.extend(files.iter().map(|a| a.to_string()));
        protoback(&args)
    };
    let import = base(&[], &["a.textpb"]);
    assert_eq!(import.code, Some(0), "{}", import.stderr);
    assert!(
        import
            .stderr
            .contains("Warning [W5]: missing dependency file:b.proto"),
        "{}",
        import.stderr
    );
    let policy = base(&["--fail-on", "W5"], &["a.textpb"]);
    assert_eq!(policy.code, Some(3), "{}", policy.stderr);
    std::fs::remove_dir_all(&out).ok();
    let named = base(&[], &["a.textpb", "nothere.textpb"]);
    assert_eq!(named.code, Some(1), "{}", named.stderr);
    assert!(
        named
            .stderr
            .contains("Error: input not found on the -I path: nothere.textpb"),
        "{}",
        named.stderr
    );
    assert!(out.join("a.proto").exists());
}

/// Test 10: under `-q`, the warning `--fail-on` turned into the failure is
/// printed, and no other.
#[test]
fn quiet_prints_the_warning_that_failed_the_run() {
    let inp = inputs("quiet_prints_the_warning_that_failed_the_run");
    let out = inp.parent().unwrap().join("out");
    let r = protoback([
        format!("-I{}", inp.display()),
        "-O".into(),
        out.display().to_string(),
        "-q".into(),
        "--fail-on".into(),
        "W5".into(),
        "a.textpb".into(),
    ]);
    assert_eq!(r.code, Some(3), "{}", r.stderr);
    let lines: Vec<&str> = r.stderr.lines().collect();
    assert!(
        lines.contains(&"Warning [W5]: missing dependency file:b.proto"),
        "{}",
        r.stderr
    );
    assert!(
        lines
            .iter()
            .all(|l| !l.starts_with("Warning [") || l.starts_with("Warning [W5]")),
        "{}",
        r.stderr
    );
}

/// Test 5, C1: each former spelling keeps its meaning on its side of
/// `instantiate`, warns in C7's form, and is refused with its new one.
#[test]
fn former_spellings_keep_their_meaning_on_each_side() {
    let inp = inputs("former_spellings_keep_their_meaning_on_each_side");
    let out = inp.parent().unwrap().join("out");
    let r = protoback([
        format!("--desc-root={}", inp.display()),
        "--proto-out".into(),
        out.display().to_string(),
        "-s".into(),
        "file:a.proto".into(),
        "a.textpb".into(),
    ]);
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    for line in [
        "protoback: deprecated: --proto-out: use -O, --out-dir",
        "protoback: deprecated: --desc-root: use -I, --import-root",
        "protoback: deprecated: -s, --seed: use --include",
    ] {
        assert!(r.stderr.contains(line), "{line}:\n{}", r.stderr);
    }
    let both = protoback(["--proto-out", "x", "-O", "y", "a.textpb"]);
    assert_eq!(both.code, Some(2), "{}", both.stderr);
    // Below `instantiate`, `--seed` is its random seed and `--descriptor`
    // its database, as before.
    let base = inp.parent().unwrap();
    let set = base.join("set.pb");
    std::fs::copy(
        fixture("../../../prototext/fixtures/prebuilt/knife.pb"),
        &set,
    )
    .unwrap();
    let inst = protoback_command([
        "instantiate",
        "--descriptor",
        set.to_str().unwrap(),
        "--seed",
        "7",
        "-q",
        "-O",
        base.join("inst").to_str().unwrap(),
        "no.such.Type",
    ])
    .output()
    .unwrap();
    let stderr = String::from_utf8_lossy(&inst.stderr);
    assert!(
        stderr.contains("protoback instantiate: deprecated: --descriptor: use -d, --db"),
        "{stderr}"
    );
    assert!(
        stderr.contains("protoback instantiate: deprecated: --seed: use --rng-seed"),
        "{stderr}"
    );
    // The type isn't there: the database was read, so the run failed there.
    assert_eq!(inst.status.code(), Some(1), "{stderr}");
}

/// Test 7, F2: `instantiate` is a subcommand of the parser, listed in the
/// help; `./instantiate` is a file, as protoback's input. (protoback reads
/// a descriptor by its extension, so a file of that bare name is then not
/// found: the point is that it is looked for as a file.)
#[test]
fn instantiate_is_a_subcommand_and_dot_slash_a_file() {
    let help = protoback_command(["help", "instantiate"]).output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Usage: protoback instantiate"));
    let dir = tmp("instantiate_is_a_subcommand_and_dot_slash_a_file");
    let out = dir.join("out");
    // `-I` absolute: the suite's via-text mode mirrors each `-I` directory,
    // resolved from the test process's directory, not the child's.
    let r = protoback_command([
        "-I",
        dir.to_str().unwrap(),
        "-O",
        out.to_str().unwrap(),
        "./instantiate",
    ])
    .current_dir(&dir)
    .output()
    .unwrap();
    let stderr = String::from_utf8_lossy(&r.stderr);
    assert!(
        stderr.contains("Error: input not found on the -I path: instantiate"),
        "{stderr}"
    );
    assert_eq!(r.status.code(), Some(1), "{stderr}");
}

/// F15: `--db-out DIR` writes the database inside DIR.
#[test]
fn db_out_writes_everything_inside() {
    let inp = inputs("db_out_writes_everything_inside");
    let db = inp.parent().unwrap().join("db");
    let r = protoback([
        format!("-I{}", inp.display()),
        "-q".into(),
        "--db-out".into(),
        db.display().to_string(),
        "a.textpb".into(),
    ]);
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    for part in ["db.desc", "hopcroft.rkyv", "index.rkyv", "proto/a.proto"] {
        assert!(db.join(part).exists(), "{part}");
    }
}

/// Spec 0553 C7, the user's rule (a): a spelling 0553 deprecates is
/// recorded as W18 but doesn't count toward `--fail-on W18` before 1.0, so
/// an unchanged command line keeps its exit; one deprecated before counts,
/// as it did.
#[test]
fn new_deprecations_do_not_fail_the_run_before_1_0() {
    let inp = inputs("new_deprecations_do_not_fail_the_run_before_1_0");
    let base = inp.parent().unwrap();
    let new = protoback([
        format!("-I{}", inp.display()),
        "--proto-out".into(),
        base.join("new").display().to_string(),
        "--fail-on".into(),
        "W18".into(),
        "a.textpb".into(),
    ]);
    assert_eq!(new.code, Some(0), "{}", new.stderr);
    assert!(
        new.stderr
            .contains("protoback: deprecated: --proto-out: use -O, --out-dir"),
        "{}",
        new.stderr
    );
    let old = protoback([
        format!("-I{}", inp.display()),
        "-O".into(),
        base.join("old").display().to_string(),
        "--use-variant".into(),
        "descriptor".into(),
        "--fail-on".into(),
        "W18".into(),
        "a.textpb".into(),
    ]);
    assert_eq!(old.code, Some(3), "{}", old.stderr);
}
