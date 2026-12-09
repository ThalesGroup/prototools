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
//!
//! A value may be a catalog name (spec 0554 S3, S9): an entry of the
//! catalog `PROTOTOOLS_CATALOG` names, unless it is also a path.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::parser::ValueSource;
use clap::ArgMatches;

use crate::catalog::{self, Catalog, NameError, Named};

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
///
/// A catalog name is read as its entry's path; a completion has no stderr
/// to report a bad catalog on, so it then names the value as typed.
pub fn for_completion() -> Option<OsString> {
    let value = crate::args::flag_value(Some("-d"), "--db")
        .or_else(|| crate::args::flag_value(None, "--descriptor-set"))
        .or_else(|| crate::args::flag_value(None, "--descriptor"))
        .or_else(from_env)?;
    let named = value
        .to_str()
        .filter(|v| catalog::is_name(v))
        .and_then(|v| {
            let c = Catalog::from_env()?.ok()?;
            match catalog::name_or_path(Some(&c), v, Path::to_path_buf) {
                Ok(Named::Entry { path, .. }) => Some(path.into_os_string()),
                _ => None,
            }
        });
    Some(named.unwrap_or(value))
}

/// The catalog's names starting with `incomplete`, for a completer of
/// `--db`'s value, beside the files it offers.
pub fn catalog_candidates(incomplete: &std::ffi::OsStr) -> Vec<clap_complete::CompletionCandidate> {
    let prefix = incomplete.to_string_lossy();
    let Some(Ok(c)) = Catalog::from_env() else {
        return vec![];
    };
    c.entries
        .iter()
        .filter(|e| e.name.starts_with(prefix.as_ref()))
        .map(|e| {
            let help = e.description.clone().unwrap_or_else(|| e.status.describe());
            clap_complete::CompletionCandidate::new(&e.name).help(Some(help.into()))
        })
        .collect()
}

/// A database as [`resolve_in`] finds it.
#[derive(Debug, PartialEq, Eq)]
pub struct Resolved {
    pub path: PathBuf,
    /// Where it was given: `--db` (or its old spelling), `PROTOTOOLS_DB`
    /// or `PROTOTEXT_DESCRIPTOR_SET`.
    pub source: String,
    /// The catalog entry it names, if any.
    pub entry: Option<String>,
}

/// The database named for this call, a catalog name read through the
/// catalog `PROTOTOOLS_CATALOG` names. A failure is said on stderr and
/// exits: 2 for a usage error, 1 for a catalog or an entry that can't be
/// read.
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
    let (value, source) = given(tool, matches, id, old)?;
    // The catalog is read only for a value that can be a name, so that a
    // run naming a path never depends on it.
    let is_name = value.to_str().is_some_and(catalog::is_name);
    let c = match is_name.then(Catalog::from_env).flatten() {
        None => return Some(value),
        Some(Ok(c)) => c,
        Some(Err(e)) => fail(tool, 1, &e),
    };
    Some(named(tool, value, source, Some(&c)).path)
}

/// [`resolve`] against a catalog the caller read (the server's
/// `--catalog`), saying where the value came from.
pub fn resolve_in(
    tool: &str,
    matches: &ArgMatches,
    id: &str,
    old: &[(&str, &str)],
    catalog: Option<&Catalog>,
) -> Option<Resolved> {
    let (value, source) = given(tool, matches, id, old)?;
    Some(named(tool, value, source, catalog))
}

fn fail(tool: &str, code: i32, message: &str) -> ! {
    if code == 2 {
        eprintln!("error: {message}");
    } else {
        eprintln!("{tool}: {message}");
    }
    std::process::exit(code)
}

/// A value read as a catalog name, else a path, relative to the working
/// directory (spec 0554 S3).
fn named(tool: &str, value: PathBuf, source: String, catalog: Option<&Catalog>) -> Resolved {
    let Some(text) = value.to_str() else {
        return Resolved {
            path: value,
            source,
            entry: None,
        };
    };
    match catalog::name_or_path(catalog, text, Path::to_path_buf) {
        Ok(Named::Path(path)) => Resolved {
            path,
            source,
            entry: None,
        },
        Ok(Named::Entry { name, path }) => Resolved {
            path,
            source,
            entry: Some(name),
        },
        Err(NameError::Ambiguous(m)) => fail(tool, 2, &format!("{source} {m}")),
        Err(NameError::Missing(m)) => fail(tool, 1, &format!("{source}: {m}")),
    }
}

/// The value given, and where: C7's order.
fn given(
    tool: &str,
    matches: &ArgMatches,
    id: &str,
    old: &[(&str, &str)],
) -> Option<(PathBuf, String)> {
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
                fail(
                    tool,
                    2,
                    &format!("{spelling} given with another old spelling: give --db only"),
                );
            }
            old_given = Some((v, *spelling));
        }
    }
    match (given, old_given) {
        (Some(_), Some((_, spelling))) => fail(
            tool,
            2,
            &format!("{spelling} and --db both given: give --db only"),
        ),
        (Some((v, _)), None) => Some((v, "--db".to_string())),
        (None, Some((v, spelling))) => {
            crate::deprecated::warn(tool, spelling, "-d, --db");
            Some((v, spelling.to_string()))
        }
        (None, None) => {
            if let Some(v) = std::env::var_os(ENV).filter(|v| !v.is_empty()) {
                Some((PathBuf::from(v), ENV.to_string()))
            } else {
                std::env::var_os(OLD_ENV)
                    .filter(|v| !v.is_empty())
                    .map(|v| (PathBuf::from(v), OLD_ENV.to_string()))
            }
        }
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

        // Spec 0554 S9: a catalog name, from --db or from the environment,
        // is its entry's path; a path, or a name the catalog lacks, is
        // itself; where it came from is kept.
        let dir = std::env::temp_dir().join(format!("db-catalog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("a.desc"), b"").expect("write");
        std::fs::write(dir.join("c.toml"), "[db.wkt]\npath = \"a.desc\"\n").expect("write");
        std::env::set_var(crate::catalog::ENV, dir.join("c.toml"));
        let m = cmd().get_matches_from(["t", "--db", "wkt", "sub"]);
        assert_eq!(resolve("t", &m, "db", &old), Some(dir.join("a.desc")));
        let m = cmd().get_matches_from(["t", "--db", "other", "sub"]);
        assert_eq!(resolve("t", &m, "db", &old), Some(PathBuf::from("other")));
        std::env::set_var(ENV, "wkt");
        let m = cmd().get_matches_from(["t", "sub"]);
        let catalog = Catalog::load(&dir.join("c.toml")).expect("catalog");
        assert_eq!(
            resolve_in("t", &m, "db", &old, Some(&catalog)),
            Some(Resolved {
                path: dir.join("a.desc"),
                source: ENV.to_string(),
                entry: Some("wkt".to_string()),
            })
        );
        std::env::remove_var(ENV);
        std::env::remove_var(crate::catalog::ENV);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
