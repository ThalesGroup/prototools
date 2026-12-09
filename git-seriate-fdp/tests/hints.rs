// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `git seriate-fdp hints` is marked experimental where users see it
//! (spec 0492 S4).

use std::process::Command;

fn help(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_git-seriate-fdp"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_command_list_marks_hints_experimental() {
    let listing = help(&["--help"]);
    let line = listing
        .lines()
        .find(|l| l.trim_start().starts_with("hints "))
        .unwrap_or_else(|| panic!("no hints in:\n{listing}"));
    assert!(line.contains("Experimental:"), "{line}");
}

#[test]
fn the_help_of_hints_says_its_format_may_change() {
    let text = help(&["hints", "--help"]);
    assert!(text.starts_with("Experimental:"), "{text}");
    assert!(text.contains("may change without notice"), "{text}");
}

/// Spec 0553 C4, F27: `advise` is a predicate, so an error, even before it
/// runs (no repository here), exits 2, never its answer 1.
#[test]
fn advise_errors_exit_two() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_git-seriate-fdp"))
        .current_dir(dir.path())
        .env("GIT_CEILING_DIRECTORIES", dir.path())
        .arg("advise")
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Spec 0553 C3: `hints -` reads its file from stdin. In a repository of
/// its own: every command of git-seriate's front ends starts by finding
/// one, and the Nix sandbox has none around the test.
#[test]
fn hints_reads_stdin() {
    use std::io::Write as _;
    let dir = tempfile::tempdir().unwrap();
    gix::init(dir.path()).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_git-seriate-fdp"))
        .current_dir(dir.path())
        .env("GIT_CEILING_DIRECTORIES", dir.path().parent().unwrap())
        .args(["hints", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"not an executable")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"file\":\"-\""));
}
