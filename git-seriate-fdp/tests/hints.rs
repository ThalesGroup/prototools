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
