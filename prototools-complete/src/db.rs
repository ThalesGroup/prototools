// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The database a command reads, named the same way everywhere (spec 0553
//! C2, C7): `-d, --db FILE`, else an old spelling (`--descriptor-set`,
//! `--descriptor`), warned once, else `PROTOTOOLS_DB`, else
//! `PROTOTEXT_DESCRIPTOR_SET`, read silently until 1.0.
//!
//! An old spelling given with `--db` is a usage error, exit 2. `--db`'s
//! value from `PROTOTOOLS_DB` doesn't count as given: the command line
//! wins over the environment. So the resolver asks clap where the value
//! came from, and takes the matches, not the parsed struct.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::parser::ValueSource;
use clap::ArgMatches;

/// The environment variable `--db` declares.
pub const ENV: &str = "PROTOTOOLS_DB";

/// Its former name, read silently when [`ENV`] is unset, until 1.0.
pub const OLD_ENV: &str = "PROTOTEXT_DESCRIPTOR_SET";

/// Where a database's parts are, given the path `--db` names.
pub struct Layout {
    /// The FileDescriptorSet.
    pub desc: PathBuf,
    /// The directory of its scoring graph (`hopcroft.rkyv`), its index
    /// (`index.rkyv`) and its sources (`proto/`).
    pub dir: PathBuf,
}

/// A directory is read as `protoback --db-out` writes it: `DIR/db.desc`,
/// its parts beside it in `DIR`. A file keeps the layout of
/// `--schema-db-out`: `X.desc`, its parts in `X/` (spec 0553 C2).
pub fn layout(path: &std::path::Path) -> Layout {
    if path.is_dir() {
        Layout {
            desc: path.join("db.desc"),
            dir: path.to_path_buf(),
        }
    } else {
        Layout {
            desc: path.to_path_buf(),
            dir: path.with_extension(""),
        }
    }
}

/// The database from the environment: [`ENV`], else [`OLD_ENV`].
pub fn from_env() -> Option<OsString> {
    std::env::var_os(ENV)
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os(OLD_ENV).filter(|v| !v.is_empty()))
}

/// The database a completion should read: the one the command being typed
/// names, in [`resolve`]'s order (`-d`, `--db`, the old spellings, then
/// the environment), so that a completion and the run it completes read
/// the same database.
pub fn for_completion() -> Option<OsString> {
    crate::args::flag_value(Some("-d"), "--db")
        .or_else(|| crate::args::flag_value(None, "--descriptor-set"))
        .or_else(|| crate::args::flag_value(None, "--descriptor"))
        .or_else(from_env)
}

/// The database named for this call.
///
/// - `id`: the argument id of `--db` (it declares `env = ENV`);
/// - `old`: the ids of the old spellings' hidden arguments, each with the
///   spelling its deprecation line names.
///
/// Global arguments are looked up in `matches` and in the subcommand's
/// matches, where clap keeps a value given after the subcommand.
pub fn resolve(
    tool: &str,
    matches: &ArgMatches,
    id: &str,
    old: &[(&str, &str)],
) -> Option<PathBuf> {
    let get = |id: &str| -> Option<(PathBuf, Option<ValueSource>)> {
        let mut m = Some(matches);
        while let Some(here) = m {
            if let Ok(Some(v)) = here.try_get_one::<PathBuf>(id) {
                return Some((v.clone(), here.value_source(id)));
            }
            m = here.subcommand().map(|(_, sub)| sub);
        }
        None
    };
    let given = get(id).filter(|(_, src)| *src == Some(ValueSource::CommandLine));
    let mut old_given = None;
    for (old_id, spelling) in old {
        if let Some((v, _)) = get(old_id) {
            if old_given.is_some() {
                eprintln!("error: {spelling} given with another old spelling: give --db only");
                std::process::exit(2);
            }
            old_given = Some((v, *spelling));
        }
    }
    match (given, old_given) {
        (Some(_), Some((_, spelling))) => {
            eprintln!("error: {spelling} and --db both given: give --db only");
            std::process::exit(2);
        }
        (Some((v, _)), None) => Some(v),
        (None, Some((v, spelling))) => {
            crate::deprecated::warn(tool, spelling, "-d, --db");
            Some(v)
        }
        (None, None) => from_env().map(PathBuf::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::{Arg, Command};

    fn cmd() -> Command {
        Command::new("t")
            .arg(
                Arg::new("db")
                    .short('d')
                    .long("db")
                    .global(true)
                    .env(ENV)
                    .value_parser(clap::value_parser!(PathBuf)),
            )
            .arg(
                Arg::new("db_old")
                    .long("descriptor-set")
                    .global(true)
                    .hide(true)
                    .value_parser(clap::value_parser!(PathBuf)),
            )
            .subcommand(Command::new("sub"))
    }

    // One test, as the environment is the process's: the cases run in turn.
    #[test]
    fn db_resolves_in_c7_order() {
        let old = [("db_old", "--descriptor-set")];
        std::env::remove_var(ENV);
        std::env::remove_var(OLD_ENV);

        // --db, before or after the subcommand.
        for args in [
            &["t", "--db", "a", "sub"][..],
            &["t", "sub", "--db", "a"][..],
        ] {
            let m = cmd().get_matches_from(args);
            assert_eq!(resolve("t", &m, "db", &old), Some(PathBuf::from("a")));
        }
        // An old spelling alone, after the subcommand.
        let m = cmd().get_matches_from(["t", "sub", "--descriptor-set", "b"]);
        assert_eq!(resolve("t", &m, "db", &old), Some(PathBuf::from("b")));

        // The old variable, silently; the new one wins over it.
        std::env::set_var(OLD_ENV, "old-env");
        let m = cmd().get_matches_from(["t", "sub"]);
        assert_eq!(resolve("t", &m, "db", &old), Some(PathBuf::from("old-env")));
        std::env::set_var(ENV, "new-env");
        let m = cmd().get_matches_from(["t", "sub"]);
        assert_eq!(resolve("t", &m, "db", &old), Some(PathBuf::from("new-env")));

        // An old spelling with PROTOTOOLS_DB set: the command line wins, no
        // "both given" error, since --db's value came from the environment.
        let m = cmd().get_matches_from(["t", "sub", "--descriptor-set", "c"]);
        assert_eq!(resolve("t", &m, "db", &old), Some(PathBuf::from("c")));

        std::env::remove_var(ENV);
        std::env::remove_var(OLD_ENV);
    }
}
