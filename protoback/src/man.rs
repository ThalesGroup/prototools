// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The man pages (spec 0556 S6): `protoback.1` and
//! `protoback-instantiate.1`, each its parser then its extras (`man/*.md`),
//! which the manual's reference pages are made from too. protoback's opens
//! with its warning codes, from the code that raises them.

/// `protoback`'s extras: its warning codes, then `man/protoback.md`.
pub fn main_extras() -> String {
    format!(
        "{}\n{}",
        warnings_section(),
        include_str!("../man/protoback.md")
    )
}

/// `protoback instantiate`'s extras.
pub const INSTANTIATE_EXTRAS: &str = include_str!("../man/protoback-instantiate.md");

/// When `PROTOBACK_GEN_MAN` names a directory, writes both pages there and
/// exits. Called before the command line is parsed.
pub fn generate_and_exit_if_requested() {
    use prototools_complete::manual::roff_page;
    prototools_complete::manual::generate_and_exit_if_requested("PROTOBACK_GEN_MAN", || {
        let main = <crate::cli::Cli as clap::CommandFactory>::command().name("protoback");
        let instantiate = crate::instantiate::command().name("protoback-instantiate");
        vec![
            (
                "protoback".to_string(),
                roff_page(main, "protoback", &main_extras()),
            ),
            (
                "protoback-instantiate".to_string(),
                roff_page(instantiate, "protoback-instantiate", INSTANTIATE_EXTRAS),
            ),
        ]
    });
}

/// The warning codes, which `--fail-on` takes (spec 0438), as an extras
/// section.
fn warnings_section() -> String {
    let mut out = String::from(
        "## Warnings\n\nEach warning line reads `Warning [CODE]: message`; \
         `--fail-on CODE` makes a code fail the run (exit status 3).\n\n",
    );
    for (code, meaning) in crate::events::CODES {
        out.push_str(&format!("- `{code}`: {meaning}\n"));
    }
    out.push_str(
        "- `A1` to `D2`: the anomalies a reconstructed *.proto* records in its comments\n",
    );
    out
}
