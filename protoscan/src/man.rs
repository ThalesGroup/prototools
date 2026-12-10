// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The man page (spec 0556 S6): the parser, then the page's extras,
//! `man/protoscan.md`, which the manual's reference page is made from too.

/// What the parser doesn't hold: exit status, environment, examples.
pub const EXTRAS: &str = include_str!("../man/protoscan.md");

/// When `PROTOSCAN_GEN_MAN` names a directory, writes `protoscan.1` there and
/// exits. Called before the arguments are parsed.
pub fn generate_and_exit_if_requested(cmd: clap::Command) {
    prototools_complete::manual::generate_and_exit_if_requested("PROTOSCAN_GEN_MAN", || {
        vec![(
            "protoscan".to_string(),
            prototools_complete::manual::roff_page(cmd, "protoscan", EXTRAS),
        )]
    });
}
