// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The catalog of databases (spec 0554 S1, S2): names the operator gives
//! databases, so that `--db NAME` and a server call's `db: NAME` don't
//! carry a machine path.
//!
//! A TOML file, written by hand:
//!
//! ```toml
//! [db.wkt]
//! path = "dbs/wkt"
//! description = "the well-known types, for tests"
//! ```
//!
//! A relative `path` is relative to the catalog file's directory, so that
//! a catalog committed beside its databases works from anywhere.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The environment variable naming the catalog file.
pub const ENV: &str = "PROTOTOOLS_CATALOG";

/// The catalog, read and checked.
#[derive(Debug)]
pub struct Catalog {
    /// The file it was read from, as given.
    pub file: PathBuf,
    /// Its entries, by name.
    pub entries: Vec<Entry>,
}

/// One database of the catalog.
#[derive(Debug)]
pub struct Entry {
    pub name: String,
    /// The path as written in the catalog.
    pub written: String,
    /// The path resolved against the catalog's directory.
    pub path: PathBuf,
    pub description: Option<String>,
    pub status: Status,
}

/// What a check without loading finds (S2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// The database's file is readable; whether its scoring graph and its
    /// index are beside it.
    Available { graph: bool, index: bool },
    /// Why it can't be used.
    Missing(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    db: BTreeMap<String, RawEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    path: String,
    description: Option<String>,
}

/// Whether `s` can be a catalog name: `[A-Za-z0-9_.-]+`, no `/`, so that
/// it is never taken for a path that names a directory (S1).
pub fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

impl Catalog {
    /// Reads and checks the catalog at `file`. An error names the file, and
    /// the line for a syntax error or an unknown key.
    pub fn load(file: &Path) -> Result<Catalog, String> {
        let text = std::fs::read_to_string(file)
            .map_err(|e| format!("catalog {}: {e}", file.display()))?;
        let parsed: File = toml::from_str(&text)
            .map_err(|e| format!("catalog {}: {}", file.display(), e.to_string().trim_end()))?;
        let base = file.parent().unwrap_or(Path::new(""));
        let mut entries = Vec::new();
        for (name, raw) in parsed.db {
            if !is_name(&name) {
                return Err(format!(
                    "catalog {}: [db.{name}]: a name is letters, digits, '_', '.' and '-' only",
                    file.display()
                ));
            }
            if let Some(d) = &raw.description {
                if d.contains('\n') {
                    return Err(format!(
                        "catalog {}: [db.{name}]: the description is one line",
                        file.display()
                    ));
                }
            }
            let path = base.join(&raw.path);
            let status = check(&path, &raw.path, base);
            entries.push(Entry {
                name,
                written: raw.path,
                path,
                description: raw.description,
                status,
            });
        }
        Ok(Catalog {
            file: file.to_path_buf(),
            entries,
        })
    }

    /// The catalog `PROTOTOOLS_CATALOG` names, if set.
    pub fn from_env() -> Option<Result<Catalog, String>> {
        let file = std::env::var_os(ENV).filter(|v| !v.is_empty())?;
        Some(Catalog::load(Path::new(&file)))
    }

    /// The entry named `name`.
    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// One line per entry: name, status, description; for an error that
    /// asks to choose among them.
    pub fn listing(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(&format!("\n  {}: {}", e.name, e.status.describe()));
            if let Some(d) = &e.description {
                out.push_str(&format!(" ({d})"));
            }
        }
        if self.entries.is_empty() {
            out.push_str("\n  (no entries)");
        }
        out
    }
}

impl Status {
    /// `available, graph` / `available, no scoring graph` / `missing: ...`.
    pub fn describe(&self) -> String {
        match self {
            Status::Available { graph: true, .. } => "available".to_string(),
            Status::Available { graph: false, .. } => "available, no scoring graph".to_string(),
            Status::Missing(why) => format!("missing: {why}"),
        }
    }
}

/// Checks a database without loading it (S2): a readable file, or a
/// directory holding `db.desc`; and whether its graph and index are there.
/// `written` and `base` say, in a failure, what was given and what it was
/// resolved against.
pub fn check(path: &Path, written: &str, base: &Path) -> Status {
    let layout = crate::db::layout(path);
    let absolute = std::path::absolute(&layout.desc).unwrap_or_else(|_| layout.desc.clone());
    if let Err(e) = std::fs::File::open(&layout.desc) {
        let against = if Path::new(written).is_absolute() {
            String::new()
        } else {
            format!(", resolved against {}", display_dir(base))
        };
        return Status::Missing(format!("{written} ({}{against}): {e}", absolute.display()));
    }
    Status::Available {
        graph: layout.dir.join("hopcroft.rkyv").is_file(),
        index: layout.dir.join("index.rkyv").is_file(),
    }
}

/// A directory for a message: `.` for the empty path.
pub fn display_dir(dir: &Path) -> String {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    std::path::absolute(dir)
        .unwrap_or_else(|_| dir.to_path_buf())
        .display()
        .to_string()
}

/// What a `--db` value, or a call's `db`, names (S3).
#[derive(Debug, PartialEq, Eq)]
pub enum Named {
    /// A catalog entry, available, at its path.
    Entry { name: String, path: PathBuf },
    /// A path, as given.
    Path(PathBuf),
}

/// Why a value names nothing usable: a usage error (both a name and a
/// path), or a failure (the entry is missing).
#[derive(Debug, PartialEq, Eq)]
pub enum NameError {
    Ambiguous(String),
    Missing(String),
}

/// Reads `value` as a catalog name, else a path (S3). `resolve` turns a
/// path value into the file it would name (relative to a root for the
/// server, to the working directory for the command lines), to refuse a
/// value that is both.
pub fn name_or_path(
    catalog: Option<&Catalog>,
    value: &str,
    resolve: impl Fn(&Path) -> PathBuf,
) -> Result<Named, NameError> {
    let Some(entry) = catalog.and_then(|c| c.get(value)) else {
        return Ok(Named::Path(PathBuf::from(value)));
    };
    let as_path = resolve(Path::new(value));
    if as_path.exists() {
        return Err(NameError::Ambiguous(format!(
            "{value} is both a catalog entry ({}) and the path {}: write ./{value} for the path, or rename the entry",
            entry.path.display(),
            as_path.display()
        )));
    }
    match &entry.status {
        Status::Available { .. } => Ok(Named::Entry {
            name: entry.name.clone(),
            path: entry.path.clone(),
        }),
        Status::Missing(why) => Err(NameError::Missing(format!("catalog entry {value}: {why}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(name: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("catalog-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }

    #[test]
    fn entries_are_checked_relative_to_the_catalog() {
        let t = tmp("checked");
        std::fs::create_dir_all(t.0.join("dbs/a")).unwrap();
        std::fs::write(t.0.join("dbs/a/db.desc"), b"").unwrap();
        std::fs::write(t.0.join("dbs/a/hopcroft.rkyv"), b"").unwrap();
        std::fs::write(t.0.join("b.desc"), b"").unwrap();
        std::fs::write(
            t.0.join("catalog.toml"),
            "[db.a]\npath = \"dbs/a\"\ndescription = \"one\"\n\
             [db.b]\npath = \"b.desc\"\n\
             [db.gone]\npath = \"nowhere\"\n",
        )
        .unwrap();
        let c = Catalog::load(&t.0.join("catalog.toml")).unwrap();
        assert_eq!(
            c.get("a").unwrap().status,
            Status::Available {
                graph: true,
                index: false
            }
        );
        assert_eq!(
            c.get("b").unwrap().status,
            Status::Available {
                graph: false,
                index: false
            }
        );
        let Status::Missing(why) = &c.get("gone").unwrap().status else {
            panic!("gone is there")
        };
        assert!(why.starts_with("nowhere ("), "{why}");
        assert!(why.contains("resolved against"), "{why}");
    }

    #[test]
    fn a_bad_catalog_is_refused() {
        let t = tmp("bad");
        for (text, says) in [
            ("[db.a\n", "line 1"),
            ("[db.a]\npath = \"x\"\nsize = 3\n", "size"),
            ("[db.\"a/b\"]\npath = \"x\"\n", "a name is"),
            ("[dbs.a]\npath = \"x\"\n", "dbs"),
            (
                "[db.a]\npath = \"x\"\ndescription = \"two\\nlines\"\n",
                "one line",
            ),
        ] {
            std::fs::write(t.0.join("c.toml"), text).unwrap();
            let e = Catalog::load(&t.0.join("c.toml")).unwrap_err();
            assert!(e.contains("c.toml") && e.contains(says), "{text:?}: {e}");
        }
    }

    #[test]
    fn a_name_or_a_path() {
        let t = tmp("named");
        std::fs::write(t.0.join("a.desc"), b"").unwrap();
        std::fs::write(
            t.0.join("c.toml"),
            "[db.a]\npath = \"a.desc\"\n[db.gone]\npath = \"x\"\n",
        )
        .unwrap();
        let c = Catalog::load(&t.0.join("c.toml")).unwrap();
        let elsewhere = |p: &Path| t.0.join("elsewhere").join(p);
        assert_eq!(
            name_or_path(Some(&c), "a", elsewhere),
            Ok(Named::Entry {
                name: "a".into(),
                path: t.0.join("a.desc")
            })
        );
        assert_eq!(
            name_or_path(Some(&c), "./a", elsewhere),
            Ok(Named::Path("./a".into()))
        );
        assert_eq!(
            name_or_path(None, "a", elsewhere),
            Ok(Named::Path("a".into()))
        );
        // A name that is also a path where it resolves.
        std::fs::create_dir_all(t.0.join("elsewhere")).unwrap();
        std::fs::write(t.0.join("elsewhere/a"), b"").unwrap();
        assert!(matches!(
            name_or_path(Some(&c), "a", elsewhere),
            Err(NameError::Ambiguous(_))
        ));
        assert!(matches!(
            name_or_path(Some(&c), "gone", elsewhere),
            Err(NameError::Missing(_))
        ));
    }
}
