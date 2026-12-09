// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! prototext's command line against its committed inventory (spec 0552 S1).

#[test]
fn inventory() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/manual/inventory/prototext.md");
    prototools_complete::inventory::check(prototext::command(), &path);
}

/// The help keeps spec 0553 C6.
#[test]
fn help_lint() {
    prototools_complete::inventory::assert_lint_clean(prototext::command());
}
