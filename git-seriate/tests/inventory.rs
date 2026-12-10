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

/// The reference page against its committed copy, and the extras'
/// examples against the parser (spec 0556 S7).
#[test]
fn reference() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/manual/reference/git-seriate.md");
    let extras = include_str!("../man/git-seriate.md");
    let page = prototools_complete::manual::markdown_page(
        git_seriate::cli::command::<git_seriate::cli::NoExtra>("git seriate"),
        extras,
    );
    prototools_complete::manual::check(&page, &path);
    prototools_complete::manual::check_examples(
        git_seriate::cli::command::<git_seriate::cli::NoExtra>("git seriate"),
        extras,
    );
}
