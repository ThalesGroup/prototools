// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! git-seriate's command line against its committed inventory (spec 0552
//! S1).

#[test]
fn inventory() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/manual/inventory/git-seriate.md");
    let cmd = git_seriate::cli::command::<git_seriate::cli::NoExtra>("git seriate");
    prototools_complete::inventory::check(cmd, &path);
}

/// The help keeps spec 0553 C6.
#[test]
fn help_lint() {
    prototools_complete::inventory::assert_lint_clean(git_seriate::cli::command::<
        git_seriate::cli::NoExtra,
    >("git seriate"));
}
