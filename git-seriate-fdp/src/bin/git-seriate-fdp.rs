// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `git seriate-fdp`: git-seriate for the protobuf descriptors embedded in
//! executables (spec 0453 S5). Every `git seriate` command, with the
//! descriptor plugins, plus `extract`.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;

use git_seriate::store::Added;
use git_seriate::Error;
use git_seriate_fdp::advise;
use git_seriate_fdp::extract::{extract_files_into, Options};
use prototools_complete::{out, outln};

#[derive(Subcommand)]
enum Fdp {
    /// Add the descriptors each FILE embeds as a snapshot.
    Extract {
        /// The identity, for one file; its path by default.
        #[arg(long)]
        id: Option<String>,
        /// Seconds since the epoch; the file's modification time by default.
        #[arg(long, value_name = "SECONDS")]
        build_time: Option<i64>,
        /// A revision number that grows with time, when the source has
        /// one: recorded and shown, not used to sort.
        #[arg(long, value_name = "N")]
        order_hint: Option<u64>,
        /// What to extract again to refresh this snapshot.
        #[arg(long, value_name = "NAME")]
        group: Option<String>,
        /// KEY=VALUE, shown, never interpreted; repeatable.
        #[arg(long = "meta", value_name = "KEY=VALUE")]
        metadata: Vec<String>,
        /// Require fields in number order, as protoc writes them: for
        /// inputs known to come from protoc.
        #[arg(long)]
        increasing_field_numbers: bool,
        /// Look into zip, gzip and zstd members, Java class files and
        /// Python modules too, nested up to 3 deep. Each descriptor found in one records its
        /// origin; changes what a snapshot holds, so a choice to make once
        /// for a history.
        #[arg(long)]
        inflate: bool,
        /// Write the snapshots as an archive of a bare repository to FILE,
        /// or to standard output for -, instead of into a repository: none
        /// is needed (unpack with `mkdir r.git && tar xf FILE -C r.git`).
        #[arg(long, value_name = "FILE")]
        tar_out: Option<PathBuf>,
        /// `sets`: each framed set an input embeds is a snapshot of its own,
        /// `<input>!set@<start>`, the rest keeping the input's identity;
        /// `none`: each input whole.
        #[arg(long, value_name = "HOW", default_value = "sets",
              value_parser = ["sets", "none"])]
        split: String,
        /// One snapshot of every file, named ID: the files are one build,
        /// such as a runfiles tree's modules.
        #[arg(long, value_name = "ID", conflicts_with = "id")]
        as_one: Option<String>,
        /// The files to scan, one per line, from FILE, or standard input for
        /// -: for more than a command line holds.
        #[arg(long = "from", value_name = "FILE")]
        files_from: Option<PathBuf>,
        /// Former spelling of --from.
        #[arg(long = "files-from", value_name = "FILE", hide = true)]
        files_from_old: Option<PathBuf>,
        /// The executables, libraries or other files to scan.
        #[arg(value_name = "FILE", required_unless_present_any = ["files_from", "files_from_old"])]
        files: Vec<PathBuf>,
    },
    /// Experimental: what each FILE tells about where its descriptors come from.
    ///
    /// One JSON line per file, beyond what the descriptors say.
    /// Experimental: the format may change without notice in any release.
    ///
    /// Go's `descriptor_vars`, `[package, suffix]` for each
    /// `<package>.fileDescriptor<suffix>` the file's symbol strings hold:
    /// `_` and 16 hex digits names the copy whose file name's SHA-256 begins
    /// with those 8 bytes, registered by that package; `_<name>_` and 16, a
    /// package and a stem, whose hash pairs nothing known; digits alone, a
    /// package only. Stripped builds have none.
    Hints {
        /// The executables to read; `-` reads one from standard input.
        #[arg(value_name = "FILE", required = true)]
        files: Vec<PathBuf>,
    },
    /// Which snapshots keep source-only options, and which strip them.
    ///
    /// Each snapshot of the store is `keeps` (a file sets an option marked
    /// `retention = RETENTION_SOURCE`), `strips` (none does, and a copy at
    /// the same path elsewhere, equal by elements, does, or a file shows the
    /// empty `features {}` protoc leaves) or `unknown`. Only `keeps` is
    /// stable: the others move as the store grows. Which options are
    /// source-only is read from every descriptor.proto the store holds, and
    /// ours. A summary of counts goes to standard error.
    Retention {
        /// The `keeps` snapshots as `<identity> <LINEAGE>` lines, for `git
        /// seriate lineage set --from -`; only those in no lineage yet.
        #[arg(long, value_name = "LINEAGE")]
        keeps_as: Option<String>,
        /// With --keeps-as: every `keeps` snapshot, stated or not.
        #[arg(long, requires = "keeps_as")]
        all: bool,
        /// Per snapshot, tab-separated, `-` for an empty field: identity,
        /// state, lineage, twins (copies elsewhere, the same file but for
        /// its source-only options, setting one), traces, the first
        /// evidence's path and option, and for a `keeps` snapshot its files
        /// lacking an option their twin keeps.
        #[arg(long)]
        states: bool,
    },
    /// What the history can't hold in one schema database, and which
    /// sources could fix it.
    Advise {
        /// The history, or one of its lineages, H/L; the current one by
        /// default.
        #[arg(long, value_name = "HISTORY")]
        into: Option<String>,
        /// Over a history, a lineage to combine, repeatable, in order, the
        /// first holding a path winning it; `default` alone if none is
        /// given. Each lineage left out is said.
        #[arg(long = "lineage", value_name = "NAME")]
        lineages: Vec<String>,
        /// Write fixups.yaml and STATUS.md into DIR.
        #[arg(short = 'O', long = "out-dir", value_name = "DIR")]
        out: Option<PathBuf>,
        /// Former spelling of --out-dir.
        #[arg(long = "out", value_name = "DIR", hide = true)]
        out_old: Option<PathBuf>,
        /// The actions as JSON.
        #[arg(long)]
        json: bool,
        /// Only check whether the generated files in --out-dir (or .) are
        /// current: exit 0 if they are, 1 if not, 2 for an error.
        #[arg(long)]
        check: bool,
        /// A protoback report (--report-out) of a build with the current
        /// fixups.yaml.
        #[arg(long = "report-out", value_name = "FILE")]
        report: Option<PathBuf>,
        /// Former spelling of --report-out.
        #[arg(long = "report", value_name = "FILE", hide = true)]
        report_old: Option<PathBuf>,
        /// With --report-out: count as a problem what the build found and
        /// advise didn't foresee (a finding attached to no problem, an idle
        /// directive), listed under "Not foreseen:".
        #[arg(long)]
        strict: bool,
    },
}

/// An old spelling folded into its new one (spec 0553 C7): C7's line; both
/// given, a usage error.
fn old_spelling<T>(new: Option<T>, new_name: &str, old: Option<T>, old_name: &str) -> Option<T> {
    match (new, old) {
        (Some(_), Some(_)) => {
            eprintln!("error: {old_name} and {new_name} both given: give {new_name} only");
            std::process::exit(2);
        }
        (None, Some(v)) => {
            git_seriate::cli::deprecated_line(old_name, new_name);
            Some(v)
        }
        (new, None) => new,
    }
}

/// The subcommand named on the command line, past the global options and
/// `-C`'s value, before clap parses it.
fn subcommand_named() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "-C" || a == "--chdir" {
            args.next();
        } else if !a.starts_with('-') {
            return Some(a);
        }
    }
    None
}

fn main() -> ExitCode {
    // `advise` is a predicate: its 1 is an answer, and any error exits 2
    // (spec 0553 C4, F27).
    if subcommand_named().as_deref() == Some("advise") {
        git_seriate::cli::set_error_status(2);
    }
    git_seriate::cli::set_man_extras(include_str!("../../man/git-seriate-fdp.md"));
    // `hints` reads the files it is given, no repository (spec 0557 F6).
    git_seriate::cli::set_no_repository(&["hints"]);
    git_seriate::cli::run::<Fdp>(
        "git seriate-fdp",
        git_seriate_fdp::kit,
        |command, repo, kit| {
            let (
                id,
                build_time,
                order_hint,
                group,
                metadata,
                increasing_field_numbers,
                inflate,
                tar_out,
                split,
                as_one,
                files_from,
                mut files,
            ) = match command {
                Fdp::Hints { files } => {
                    for file in files {
                        // `-` reads standard input (spec 0553 C3).
                        let read = if file.as_os_str() == "-" {
                            let mut data = Vec::new();
                            std::io::Read::read_to_end(&mut std::io::stdin(), &mut data)
                                .map(|_| data)
                        } else {
                            std::fs::read(&file)
                        };
                        let bytes = read.map_err(|e| {
                            Error::Io(std::io::Error::new(
                                e.kind(),
                                format!("{}: {e}", file.display()),
                            ))
                        })?;
                        let mut line = git_seriate_fdp::hints::hints(&bytes);
                        line["file"] = file.display().to_string().into();
                        outln!("{line}");
                    }
                    return Ok(());
                }
                Fdp::Retention {
                    keeps_as,
                    all,
                    states,
                } => {
                    git_seriate::cli::refuse_former_layout(repo, kit)?;
                    let options = git_seriate_fdp::retention::Options {
                        keeps_as,
                        all,
                        states,
                    };
                    let (out, summary) = git_seriate_fdp::retention::run(repo, &options)?;
                    out!("{out}");
                    // A diagnostic: `-q` hides it (spec 0553 C2, F30).
                    write!(git_seriate::cli::notes(), "{summary}")?;
                    return Ok(());
                }
                Fdp::Advise {
                    into,
                    lineages,
                    out,
                    out_old,
                    json,
                    check,
                    report,
                    report_old,
                    strict,
                } => {
                    let out = old_spelling(out, "-O, --out-dir", out_old, "--out");
                    let report = old_spelling(report, "--report-out", report_old, "--report");
                    if strict && report.is_none() {
                        eprintln!("error: --strict needs --report-out");
                        std::process::exit(2);
                    }
                    let options = advise::Options {
                        into,
                        lineages,
                        out,
                        json,
                        check,
                        report,
                        strict,
                    };
                    git_seriate::cli::refuse_former_layout(repo, kit)?;
                    let mut text = String::new();
                    let status = advise::run(repo, kit, &advise::Generic, &options, &mut text)?;
                    out!("{text}");
                    if status != 0 {
                        std::process::exit(i32::from(status));
                    }
                    return Ok(());
                }
                Fdp::Extract {
                    id,
                    build_time,
                    order_hint,
                    group,
                    metadata,
                    increasing_field_numbers,
                    inflate,
                    tar_out,
                    split,
                    as_one,
                    files_from,
                    files_from_old,
                    files,
                } => (
                    id,
                    build_time,
                    order_hint,
                    group,
                    metadata,
                    increasing_field_numbers,
                    inflate,
                    tar_out,
                    split,
                    as_one,
                    old_spelling(files_from, "--from", files_from_old, "--files-from"),
                    files,
                ),
            };
            if let Some(list) = &files_from {
                let text = if list.as_os_str() == "-" {
                    std::io::read_to_string(std::io::stdin())?
                } else {
                    std::fs::read_to_string(list).map_err(|e| {
                        Error::Io(std::io::Error::new(
                            e.kind(),
                            format!("{}: {e}", list.display()),
                        ))
                    })?
                };
                files.extend(text.lines().filter(|l| !l.is_empty()).map(PathBuf::from));
            }
            let metadata = metadata
                .into_iter()
                .map(|kv| match kv.split_once('=') {
                    Some((k, v)) => Ok((k.to_string(), v.to_string())),
                    None => Err(Error::Refused(format!("--meta {kv:?}: expected KEY=VALUE"))),
                })
                .collect::<Result<_, _>>()?;
            let options = Options {
                id,
                build_time,
                order_hint,
                group,
                metadata,
                increasing_field_numbers,
                inflate,
                no_split: split == "none",
                as_one,
            };
            if tar_out.is_none() {
                git_seriate::cli::refuse_former_layout(repo, kit)?;
            }
            let mut warnings = Vec::new();
            let mut archive = git_seriate::archive::Archive::new();
            let mut sink = match &tar_out {
                Some(_) => git_seriate::store::Sink::Archive(&mut archive),
                None => git_seriate::store::Sink::Repo(repo),
            };
            // Into a repository, a snapshot a history holds is met with it
            // (spec 0500); an archive meets none.
            let meeter = git_seriate::cli::meeter(repo, kit)?;
            let meets = tar_out.is_none().then_some(&meeter);
            let outcomes =
                extract_files_into(repo, &mut sink, meets, kit, &files, &options, &mut warnings)?;
            if let Some(out) = &tar_out {
                archive.write_to_path(out)?;
            }
            let mut notes = git_seriate::cli::notes();
            for w in &warnings {
                writeln!(notes, "warning: {w}")?;
            }
            // Standard output holds the archive with `--tar-out -`.
            let say = |line: String| {
                if tar_out.as_deref() == Some(std::path::Path::new("-")) {
                    eprintln!("{line}");
                } else {
                    outln!("{line}");
                }
            };
            // An input's parts (spec 0495): its rest may hold nothing while
            // its sets were written, so "no descriptor" only for an input
            // none of whose parts was.
            let found: std::collections::HashSet<String> = outcomes
                .iter()
                .filter(|o| !matches!(o.added, Added::Nothing))
                .map(|o| o.input.clone())
                .collect();
            for o in outcomes {
                match o.added {
                    Added::Written { identity, rejected } => {
                        for r in &rejected {
                            writeln!(notes, "{}: refused {} ({})", o.input, r.name, r.reason)?;
                        }
                        say(format!("added {identity}"));
                    }
                    Added::Unchanged { identity } => say(format!("unchanged {identity}")),
                    Added::Replaced { identity } => say(format!(
                        "replaced {identity}: the original of the copy rebuilt from its history"
                    )),
                    Added::Refused { .. } => {}
                    Added::Nothing if !found.contains(&o.input) => {
                        say(format!("{}: no descriptor", o.input));
                    }
                    Added::Nothing => {}
                }
            }
            git_seriate::cli::met(&meeter, kit)
        },
    )
}

#[cfg(test)]
mod inventory {

    /// The reference page against its committed copy, and the extras'
    /// examples against the parser (spec 0556 S7).
    #[test]
    fn reference() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/manual/reference/git-seriate-fdp.md");
        let page = prototools_complete::manual::markdown_page(
            git_seriate::cli::command::<super::Fdp>("git seriate-fdp"),
            include_str!("../../man/git-seriate-fdp.md"),
        );
        prototools_complete::manual::check(&page, &path);
        prototools_complete::manual::check_examples(
            git_seriate::cli::command::<super::Fdp>("git seriate-fdp"),
            include_str!("../../man/git-seriate-fdp.md"),
        );
    }
    /// The command line against its committed inventory (spec 0552 S1).
    #[test]
    fn inventory() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/manual/inventory/git-seriate-fdp.md");
        prototools_complete::inventory::check(
            git_seriate::cli::command::<super::Fdp>("git seriate-fdp"),
            &path,
        );
    }

    /// The help keeps spec 0553 C6.
    #[test]
    fn help_lint() {
        prototools_complete::inventory::assert_lint_clean(git_seriate::cli::command::<super::Fdp>(
            "git seriate-fdp",
        ));
    }
}
